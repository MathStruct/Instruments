# julia --project=training training/scripts/t096_literature_piano.jl export <name>|all
module T096

using Printf, SHA
import InstrumentsTraining.Piano.LiteraturePiano as LP
using InstrumentsTraining.Piano.PianoModelFile: write_piano_model, validate_piano_model
using InstrumentsTraining.Piano.PhysicalExport: physical_golden

const VERSION = "2026-12-19"

# Citations identify published facts and equations. The articles themselves are
# not redistributed. The source schema requires a licence for every entry.
const BIBLIOGRAPHY = [
    ("H. A. Conklin Jr.", "Design and tone in the mechanoacoustic piano. Part I. Piano hammers and tonal effects", "JASA 99, 3286–3296 (1996)", ""),
    ("H. A. Conklin Jr.", "Design and tone in the mechanoacoustic piano. Part II. Piano structure", "JASA 100, 695–708 (1996)", ""),
    ("H. A. Conklin Jr.", "Design and tone in the mechanoacoustic piano. Part III. Piano strings and scale design", "JASA 100, 1286–1298 (1996)", ""),
    ("A. Chaigne and A. Askenfelt", "Numerical simulations of piano strings. I. A physical model for a struck string using finite difference methods", "JASA 95, 1112–1118 (1994)", ""),
    ("A. Chaigne and A. Askenfelt", "Numerical simulations of piano strings. II. Comparisons with measurements and systematic exploration of some hammer-string parameters", "JASA 95, 1631–1640 (1994)", ""),
    ("A. Askenfelt and E. V. Jansson", "From touch to string vibrations. II. The motion of the key and hammer", "JASA 90, 2383–2393 (1991)", ""),
    ("A. Stulov", "Hysteretic model of the grand piano hammer felt", "JASA 97, 2577–2585 (1995)", ""),
    ("D. A. Russell and T. D. Rossing", "Testing the nonlinearity of piano hammers using residual shock spectra", "Acta Acustica united with Acustica 84, 967–975 (1998)", ""),
    ("H. Fletcher", "Normal vibration frequencies of a stiff piano string", "JASA 36, 203–209 (1964)", ""),
    ("N. H. Fletcher and T. D. Rossing", "The Physics of Musical Instruments", "2nd ed., Springer (1998)", ""),
    ("M. Igrec", "Pianos Inside Out: Tuning", "In Tune Press (2013)", ""),
    ("C. Valette and C. Cuesta", "Mécanique de la corde vibrante", "Hermès, Paris (1993)", ""),
    ("J. Bensa, S. Bilbao, R. Kronland-Martinet and J. O. Smith", "The simulation of piano string vibration: From physical models to finite difference schemes and digital waveguides", "JASA 114, 1095–1107 (2003)", ""),
    ("G. Weinreich", "Coupled piano strings", "JASA 62, 1474–1484 (1977)", ""),
    ("C. E. Gough", "The theory of string resonances on musical instruments", "Acustica 49, 124–141 (1981)", ""),
    ("N. Giordano", "Mechanical impedance of a piano soundboard", "JASA 103, 2128–2133 (1998)", ""),
    ("K. Ege, X. Boutillon and M. Rébillat", "Vibroacoustics of the piano soundboard: (Non)linearity and modal properties in the low- and mid-frequency ranges", "JSV 332, 1288–1305 (2013)", "https://arxiv.org/abs/1212.2323"),
    ("K. Ege and X. Boutillon", "Global and local synthetic descriptions of the piano soundboard", "Forum Acusticum, Aalborg (2011)", "https://arxiv.org/abs/1210.5109"),
    ("K. Ege and X. Boutillon", "Synthetic description of the piano soundboard mechanical mobility", "Proceedings of the International Symposium on Music Acoustics, Sydney and Katoomba (2010)", "https://arxiv.org/abs/1210.5688"),
    ("J. Chabassier, A. Chaigne and P. Joly", "Modeling and simulation of a grand piano", "JASA 134, 648–665 (2013)", ""),
    ("B. Bank and L. Sujbert", "Generation of longitudinal vibrations in piano strings: From physics to sound synthesis", "JASA 117, 2268–2278 (2005)", ""),
]

function paper_sources()
    map(BIBLIOGRAPHY) do (author, title, venue, url)
        source = Dict("author"=>author, "name"=>title, "attribution"=>venue,
            "license"=>"Published facts and physical laws")
        isempty(url) || (source["url"] = url)
        source
    end
end

function model_tables(d)
    (; model, geometry, source) = LP.build_model(d)
    t = LP.physical_tensors(model)
    S,Q,P = size(t["partial.freq_hz"])[2:4]
    board = model.soundboard
    law = model.velocity_law
    for (name, values) in (
            "length_m" => [g.length_m for g in geometry],
            "tension_n" => [g.tension for g in geometry],
            "core_diameter_mm" => [1000g.core for g in geometry],
            "linear_density_kg_m" => [g.density for g in geometry],
            "log10_B" => [log10(g.B) for g in geometry],
            "cents_et" => [1200log2(g.f0/LP.et(g.midi)) for g in geometry])
        t["curve.$name.knots"] = Float32.(collect(LP.MIDI))
        t["curve.$name.values"] = Float32.(values)
    end
    manifest = Dict{String,Any}(
        "format"=>"piano-modal", "format_version"=>8, "model"=>"physical",
        "name"=>d.name, "model_version"=>VERSION, "units"=>"SI", "reference_rate_hz"=>LP.RATE,
        "keys"=>Dict("first_midi"=>21, "count"=>88),
        "max_strings"=>S, "polarisations"=>Q, "max_partials"=>P, "channels"=>2,
        "channel_names"=>["Virtual mic left", "Virtual mic right"],
        "soundboard_modes"=>length(board.freq_hz), "coupled_soundboard_modes"=>board.n_coupled,
        "velocity"=>Dict("v_min"=>law.v_min, "v_max"=>law.v_max, "gamma"=>law.gamma),
        "bridge"=>Dict("y0"=>board.y0, "direct_gain"=>board.direct_gain),
        "damper"=>Dict("placeholder"=>false),
        "license"=>d.hybrid ? "CC-BY-4.0" : "MIT", "sources"=>paper_sources(),
        "fit"=>Dict("commit"=>readchomp(Cmd(`git rev-parse HEAD`; dir=LP.ROOT)),
            "julia_manifest_sha256"=>bytes2hex(sha256(read(joinpath(LP.ROOT, "training/Manifest.toml")))),
            "tasks"=>["T-058","T-060","T-067","T-096"]),
        "golden"=>Dict("rate_hz"=>LP.RATE, "seconds"=>2.0,
            # Rust's Ultra culling drops the quiet partials of a released note, and with them their share
            # of the bridge load the next strike sees (engine.rs, set_active_len); Julia keeps every
            # partial. On these many-mode plates that is up to ~3e-3 of peak (T-096 F5); the hybrid
            # stays below 1e-4.
            "max_abs_error_rel_peak"=>d.hybrid ? 1e-4 : 5e-3,
            "block_sizes"=>[1,64,513]),
        "phantom"=>Dict("kind"=>"longitudinal_modes", "max_modes"=>size(t["phantom.freq_hz"],2),
            "max_partial_hz"=>model.phantom.max_partial_hz, "dc_block_hz"=>model.phantom.dc_block_hz),
    )
    if source !== nothing
        for field in ("channel_names", "bridge", "attack", "noises")
            manifest[field] = source.manifest[field]
        end
        manifest["sources"] = vcat(source.manifest["sources"], manifest["sources"])
        for (name, tensor) in source.tensors
            if startswith(name,"soundboard.") || startswith(name,"attack.") || startswith(name,"noise.")
                t[name] = tensor
            end
        end
        # The breath grid indexes the string-mode layout, which changes in the
        # hybrid. Copy common modes, use the fitted silence floor for new modes
        # and leave format-required padding at zero.
        name = "noise.pedal_breath_excite_db"
        breath = zeros(Float32, 88, S, Q, P)
        old = source.tensors[name]
        old_count = source.tensors["string.n_partials"]
        for (k,key) in enumerate(model.keys), s in 1:key.n_strings
            shared = min(key.n_partials, old_count[k,s])
            breath[k,s,:,1:shared] .= old[k,s,:,1:shared]
            breath[k,s,:,shared+1:key.n_partials] .= -200.0f0
        end
        t[name] = breath
    end
    (; tensors=t, manifest)
end

function export_model(d; out=joinpath(LP.ROOT,"models/piano",d.name,VERSION))
    (; tensors, manifest) = model_tables(d)
    golden = physical_golden(tensors, manifest)
    mkpath(out)
    write_piano_model(out; tensors, manifest, golden)
    validate_piano_model(out)
    license = read(joinpath(d.hybrid ? LP.SALAMANDER : LP.ROOT, "LICENSE"))
    write(joinpath(out,"LICENSE"), license)
    open(joinpath(out,"ATTRIBUTION.md"), "w") do io
        println(io, "# ", d.display_name, "\n")
        if d.hybrid
            println(io, read(joinpath(LP.SALAMANDER,"ATTRIBUTION.md"),String))
            println(io, "\nThe committed physical model supplies the board, bridge, attack and mechanical noises.\n")
        else
            println(io, "Generated from published acoustic measurements and physical laws. Model data are MIT-licensed.\n")
        end
        println(io, "## Bibliography\n")
        for (author,title,venue,url) in BIBLIOGRAPHY
            link = isempty(url) ? "" : " [Publication]($url)"
            println(io, "- $author. *$title*. $venue.$link")
        end
    end
    @printf("Exported & validated %s (golden peak = %.4f, %d events)\n",
        out, maximum(abs,golden["output"]), length(golden["events.sample"]))
end

function main(args)
    length(args) == 2 || error("usage: t096_literature_piano.jl export <name>|all | report <name>")
    cmd, name = args
    if cmd == "export"
        foreach(export_model, name == "all" ? LP.DESIGNS : (LP.design(name),))
    elseif cmd == "report"
        LP.report(stdout,LP.design(name))
    else
        error("unknown command: $cmd")
    end
end

end # module

abspath(PROGRAM_FILE) == (@__FILE__) && T096.main(ARGS)
