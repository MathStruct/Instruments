---
title: "Electric piano 16 — The Clavinet: a string struck and held by the same rubber tip"
---
# Electric piano 16 — The Clavinet: a string struck and held by the same rubber tip

> [!tip] Builds on
> [[piano-01-the-ideal-string|Piano 01]] (modes of a string), [[piano-04-stiffness-and-inharmonicity|Piano 04]] (stiffness), [[electric-piano-04-the-rhodes-pickup|Electric piano 04]] (a magnetic pickup). Next: [[electric-piano-17-the-clavinet-release-and-yarn|17 Release and yarn]].

> [!info] Where the figures come from
> Unless marked, from Gabrielli, Välimäki, Penttinen, Squartini and Bilbao (2013), who measured one Hohner D6; cited as **[G13]**. *Derived* marks our own calculation, *unknown* a value no source read here gives. The other sources are at the end of [[electric-piano-18-the-clavinet-pickups-and-preamp|page 18]].

The Clavinet is an electric clavichord: 60 keys from F1 to E6, **one string per key**, the lowest 23 wound, the rest plain. There is no hammer that flies and falls back. Under each key sits a rubber tip, the **tangent**. It pushes the string down onto a metal stud, the **anvil**, and holds it there as long as the key is down.

```text
 tuning pin                         tangent (key)                                  tailpiece
    │  yarn (damps)                    ▼                                               │
    ├──≈≈≈≈≈──────────────────────────┼────────────────────────────═════════──═══─────┤
    │      non-speaking part           ▲          speaking part     centre     bridge   │
    │      about 16 % of the string  anvil        about 84 %        pickup     pickup   │
```

So the tip is **exciter and termination at once**. That is what separates the Clavinet from every instrument in this project so far:

- the piano's hammer leaves the string, and the string's ends never move ([[piano-05-the-hammer|Piano 05]]);
- here the string gets a **new end** at the moment of the strike, and loses it at release ([[electric-piano-17-the-clavinet-release-and-yarn|page 17]]).

## The strike is a moving end

Take the speaking part as a string of length $L$ from the anvil ($z = 0$) to the tailpiece ($z = L$). The tangent moves its end by a distance $d$ in a time $\tau = d/v$ at speed $v$, then the anvil stops it. For the ideal string and a constant speed, each mode ends up with the amplitude (*derived*)

$$
|q_n| = \frac{2d}{n\pi}\,\left|\operatorname{sinc}(f_n \tau)\right|,\qquad \operatorname{sinc}(u)=\frac{\sin \pi u}{\pi u}.
$$

The displacement spectrum falls like $1/n$. The pickups read velocity, which multiplies by $f_n$, so they see a **flat** spectrum up to about $1/\tau$: a bright, buzzing tone rich in high partials, as heard.

Two consequences follow, both to be tested on recordings:

- **Playing harder makes the tone brighter, but hardly makes its low partials louder.** The distance $d$ is fixed by the mechanism; only $\tau$ shrinks. In this ideal picture the first null of the spectrum sits at $v/d$. [G13] uses key speeds of 1–4 m/s and measured at most 1 mm peak to peak of string motion; with $d \approx 1$ mm that null moves from about 1 to 4 kHz (*derived*). The real $d$ is unknown.
- **A real tip is not that simple.** The rubber compresses and the string can bounce on the anvil. [G13] found one smooth, roughly triangular pulse at the start of low and middle notes, and shaped its excitation by a fitted polynomial, stretched by key speed. High notes start without a clear pulse.

The strike also knocks on the instrument's body. This **knock** reaches the pickups through the string, has most of its energy below 1.2 kHz, and is plainly heard in high notes, where the tone does not cover it.

## The held string

While held, the string is an ordinary stiff string with $f_n = n f_0\sqrt{1 + B n^2}$ ([[piano-04-stiffness-and-inharmonicity|Piano 04]]):

- **Inharmonicity:** $B$ from $5\cdot10^{-4}$ at F1 to about $10^{-4}$ from D3 upwards, with a small step where the wound strings end. At F1 the 20th partial is 1.6 semitones sharp (*derived*), which [G13] rates as clearly audible; in the treble the effect is below the threshold of hearing.
- **Decay:** the string loses little energy, as there is no soundboard to drive. $T_{60}$ reaches 20 s and more in the bass, is shorter in the treble, and falls with partial number, with ripples.
- **Beating:** partials up to about E4 sometimes beat at 0.5–2 Hz by as much as 15 dB, irregularly from one strike to the next. [G13] left the cause open.
- **Pitch** is steady to 1–2 cents while a note is held evenly.

## Pressure bends the pitch

The player's finger stays connected to the string through key and tip, as on a clavichord. The owner's manual says the intonation depends on key pressure, and asks for a firm touch. More pressure stretches the string over the anvil, and the pitch rises by $\Delta f/f \approx \Delta T/2T$ for a tension change $\Delta T$. How far it bends is unknown. As a control it maps naturally to **aftertouch**, polyphonic where the keyboard has it.

## What the model needs

Per key: $f_0$, $B$, decays, the ratio of the two string parts, the strike's distance and pulse shape over speed, and a knock. Not needed: a hammer model with a separation, since the tip never lets go before the key does.
