//! The parameters as the server last reported them, with this client's changes on top.

use instruments_gui::ParamAccess;
use instruments_params::ParamTable;
use instruments_remote_protocol::ClientMessage as C;
use std::{
    cell::{Cell, RefCell},
    sync::{Arc, Mutex},
};
pub type Queue = Arc<Mutex<Vec<C>>>;

pub struct RemoteParamStore {
    pub(super) disabled_reasons: Vec<(u32, String)>,
    table: ParamTable,
    values: RefCell<Vec<f32>>,
    gestures: RefCell<Vec<bool>>,
    deferred: RefCell<Vec<Option<f32>>>,
    pub(super) paired: Cell<bool>,
    pub(super) outgoing: Queue,
}
impl RemoteParamStore {
    pub fn new(table: ParamTable, outgoing: Queue) -> Self {
        Self {
            table,
            disabled_reasons: vec![],
            values: RefCell::new(table.entries().iter().map(|d| d.default).collect()),
            deferred: RefCell::new(vec![None; table.entries().len()]),
            gestures: RefCell::new(vec![false; table.entries().len()]),
            paired: Cell::new(false),
            outgoing,
        }
    }
    pub fn apply_server_value(&self, id: u32, value: f32) {
        if let Some(i) = self.table.index(id)
            && value.is_finite()
        {
            let value = self.table.entries()[i].clamp(value);
            if self.gestures.borrow()[i] {
                self.deferred.borrow_mut()[i] = Some(value);
            } else {
                self.values.borrow_mut()[i] = value;
            }
        }
    }
    pub fn set_paired(&self, paired: bool) {
        self.paired.set(paired);
        if !paired {
            self.gestures.borrow_mut().fill(false);
            self.deferred.borrow_mut().fill(None);
        }
    }
}
impl ParamAccess for RemoteParamStore {
    fn param_disabled_reason(&self, index: usize) -> Option<String> {
        let id = self.table.entries()[index].id;
        self.disabled_reasons
            .iter()
            .find(|r| r.0 == id)
            .map(|r| r.1.clone())
    }
    fn table(&self) -> ParamTable {
        self.table
    }
    fn value(&self, i: usize) -> f32 {
        self.values.borrow()[i]
    }
    fn set(&self, i: usize, v: f32) {
        if self.paired.get() && v.is_finite() {
            let d = &self.table.entries()[i];
            let value = d.clamp(v);
            self.deferred.borrow_mut()[i] = None;
            self.values.borrow_mut()[i] = value;
            self.outgoing
                .lock()
                .unwrap()
                .push(C::SetParam { id: d.id, value });
        }
    }
    fn set_gesture(&self, i: usize, active: bool) -> bool {
        if !self.paired.get() || self.gestures.borrow()[i] == active {
            return false;
        }
        self.gestures.borrow_mut()[i] = active;
        if !active && let Some(latest) = self.deferred.borrow_mut()[i].take() {
            self.values.borrow_mut()[i] = latest;
        }
        let id = self.table.entries()[i].id;
        self.outgoing.lock().unwrap().push(if active {
            C::GestureBegin { id }
        } else {
            C::GestureEnd { id }
        });
        true
    }
}
