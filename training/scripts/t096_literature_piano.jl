# julia --project=training training/scripts/t096_literature_piano.jl export <name>|mit|all
#                                                                 report <name>|mit|all
#                                                                 listen [OUT_DIR]
# `export mit` re-exports only the four MIT designs without touching the D4-frozen Salamander hybrid.
# `listen` (T-115) renders the listening clips of all five committed models through the Rust
# engine (`cargo build --release -p instruments-demos` first) into OUT_DIR (default data/t115/).
module T096

using Printf, SHA
import InstrumentsTraining.Piano.LiteraturePiano as LP
using InstrumentsTraining.Piano.PianoModelFile: write_piano_model, validate_piano_model
using InstrumentsTraining.Piano.PhysicalExport: physical_golden
using InstrumentsTraining.Piano.VelocityFit: write_smf
using InstrumentsTraining.Wav: read_wav, write_wav

const MIT_VERSION = LP.MIT_VERSION
const HYBRID_VERSION = LP.HYBRID_VERSION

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
        "name"=>d.name, "model_version"=>LP.model_version(d), "units"=>"SI", "reference_rate_hz"=>LP.RATE,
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
            "tasks"=>d.hybrid ? ["T-058","T-060","T-067","T-096","T-116"] :
                ["T-058","T-060","T-067","T-096","T-116","T-117"]),
        "golden"=>Dict("rate_hz"=>LP.RATE, "seconds"=>2.0,
            # Golden parity is measured with trailing-chunk culling disabled (T-114), holding
            # every model to 1e-4; Ultra culling's cost is bounded separately.
            "max_abs_error_rel_peak"=>1e-4,
            "block_sizes"=>[1,64,513]),
        "phantom"=>Dict("kind"=>"longitudinal_modes", "max_modes"=>size(t["phantom.freq_hz"],2),
            "max_partial_hz"=>model.phantom.max_partial_hz, "dc_block_hz"=>model.phantom.dc_block_hz),
    )
    if source === nothing
        synth = LP.synthetic_attack_and_noises(d, model, geometry)
        manifest["attack"] = synth.attack_manifest
        manifest["noises"] = synth.noises_manifest
        merge!(t, synth.tensors)
    else
        for field in ("channel_names", "attack", "noises")
            manifest[field] = source.manifest[field]
        end
        manifest["sources"] = vcat(source.manifest["sources"], manifest["sources"])
        for (name, tensor) in source.tensors
            if name in ("soundboard.freq_hz", "soundboard.sigma") ||
                    startswith(name,"attack.") || startswith(name,"noise.")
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

function export_model(d; out=joinpath(LP.ROOT,"models/piano",d.name,LP.model_version(d)))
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
            println(io, "\nThe committed physical model supplies the board frequencies, damping, directivity, attack and mechanical noises. Coupled bridge participation (`bridge_mu`) and soundboard output gains are rescaled relative to the source model to keep string–board coupling sub-critical with SI string admittance while preserving the fitted board transfer shape.\n")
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

"""
    listen(out; bin)

Per design in `out/<name>/`: `notes.wav` (the [`LP.listening_notes`](@ref) one after another,
0.3 s apart, at the engine's raw level, lowered as a whole to a −1 dBFS peak if it would clip),
`chord.wav`, `phrase.wav`, and `noises.wav` (peak −1 dBFS, as `instruments-demos measure` writes
them), plus the single notes in `notes/`. The MIDI files are `out/chord.mid`, `out/phrase.mid`,
and `out/noises.mid`.
"""
function listen(out=joinpath(LP.ROOT, "data", "t115");
                bin=joinpath(LP.ROOT, "target", "release", "instruments-demos"))
    isfile(bin) || error("$bin is missing: cargo build --release -p instruments-demos")
    mkpath(out)
    mids = Dict(name => joinpath(out, name * ".mid") for name in ("chord", "phrase", "noises"))
    write_smf(mids["chord"], LP.listening_chord()...)
    write_smf(mids["phrase"], LP.listening_phrase()...)
    write_smf(mids["noises"], LP.listening_noises()...)
    for d in LP.DESIGNS
        model = joinpath(LP.ROOT, "models", "piano", d.name, LP.model_version(d))
        dir = joinpath(out, d.name)
        rows = LP.listening_notes(d)
        mkpath(dir)
        spec = joinpath(dir, "notes.csv")
        open(spec, "w") do io
            println(io, "id,key,velocity,duration_s,release_s")
            foreach(r -> println(io, join((r.id, r.key, r.velocity, r.duration_s, r.release_s), ',')), rows)
        end
        run(`$bin eval-notes $spec $(joinpath(dir, "notes")) --model $model`)
        gap = zeros(round(Int, 0.3 * LP.RATE), 2)
        parts = Matrix{Float64}[]
        for r in rows
            x, fs = read_wav(joinpath(dir, "notes", r.id * ".wav"))
            fs == LP.RATE || error("$(r.id): rate $fs")
            push!(parts, x, gap)
        end
        x = reduce(vcat, parts)
        gain = min(1.0, 10^(-1 / 20) / maximum(abs, x))   # lowered only where it would clip
        write_wav(joinpath(dir, "notes.wav"), gain .* x, LP.RATE; bits=32, float=true)
        @printf("%s: notes.wav gain %.1f dB\n", d.name, 20log10(gain))
        for (name, mid) in mids
            tmp = joinpath(dir, name)
            run(`$bin measure $mid $tmp --model $model`)
            mv(joinpath(tmp, "render.wav"), joinpath(dir, name * ".wav"); force=true)
            rm(tmp; recursive=true)
        end
        spots = [LP.note_name(r.key) for r in rows[10:end]]
        println(d.display_name, ": ", dir, isempty(spots) ? "" : "  (dead spots: " * join(spots, ", ") * ")")
    end
end

function main(args)
    usage = "usage: t096_literature_piano.jl export <name>|mit|all | report <name>|mit|all | listen [OUT_DIR]"
    if !isempty(args) && args[1] == "listen" && length(args) <= 2
        return listen(args[2:end]...)
    end
    length(args) == 2 || error(usage)
    cmd, name = args
    targets = name == "all" ? LP.DESIGNS :
        name == "mit" ? Tuple(d for d in LP.DESIGNS if !d.hybrid) :
        (LP.design(name),)
    if cmd == "export"
        foreach(export_model, targets)
    elseif cmd == "report"
        foreach(d -> (LP.report(stdout, d); println()), targets)
    else
        error("unknown command: $cmd")
    end
end

end # module

abspath(PROGRAM_FILE) == (@__FILE__) && T096.main(ARGS)
