"""
    build_blind_pack(dir, systems; run_id, abx_trials, mushra_trials, seed, fs)

ABX items contain `(; register, model, audio)`; MUSHRA items contain
`(; dataset, audio)`. Audio maps system names to already matched clips, with
reserved names `reference` and `anchor`. Integer trial counts generate metadata
fixtures. Each item gets its own random assignment and opaque paths.
"""
function build_blind_pack(dir, systems; run_id = "t022", abx_trials = 16,
                          mushra_trials = 12, seed = 20261210, fs = 48000)
    length(unique(systems)) == length(systems) && "reference" in systems ||
        throw(ArgumentError("system names must be distinct and include reference"))
    candidates = filter(s -> s ∉ ("reference", "anchor"), systems)
    isempty(candidates) && throw(ArgumentError("at least one candidate is required"))
    if abx_trials isa Integer
        abx_trials = [(; register = REGISTERS[mod1(i, length(REGISTERS))][1],
            model = last(candidates), audio = nothing) for i in 1:abx_trials]
    end
    if mushra_trials isa Integer
        mushra_trials = [(; dataset = "salamander", audio = nothing) for _ in 1:mushra_trials]
    end
    rng = MersenneTwister(seed)
    mkpath(joinpath(dir, "audio"))
    function clip(id, label, audio, system)
        name = "$(id)_$(label).wav"
        audio === nothing || write_wav(joinpath(dir, "audio", name), audio[system], fs)
        return "audio/$name"
    end
    public_abx, public_mushra = NamedTuple[], NamedTuple[]
    private_abx, private_mushra = Dict{String,Any}(), Dict{String,Any}()
    for (i, trial) in enumerate(abx_trials)
        id = @sprintf("abx_%02d", i)
        trial.model in candidates || throw(ArgumentError("unknown ABX model"))
        a, b = ["reference", trial.model][randperm(rng, 2)]
        choice = rand(rng, Bool) ? "a" : "b"
        push!(public_abx, (; id, trial.register, a = clip(id, "a", trial.audio, a),
            b = clip(id, "b", trial.audio, b), x = clip(id, "x", trial.audio, choice == "a" ? a : b)))
        private_abx[id] = (; a, b, choice, model = trial.model, trial.register)
    end
    for (i, trial) in enumerate(mushra_trials)
        id = @sprintf("mushra_%02d", i)
        labels = ["c$j" for j in eachindex(systems)]
        mapping = Dict(zip(labels, systems[randperm(rng, length(systems))]))
        audio = Dict(l => clip(id, l, trial.audio, mapping[l]) for l in labels)
        push!(public_mushra, (; id, trial.dataset, clips = labels, audio,
                               ref = clip(id, "ref", trial.audio, "reference")))
        private_mushra[id] = (; trial.dataset, systems = mapping)
    end
    manifest = (; run_id, abx = public_abx, mushra = public_mushra)
    key = (; run_id, abx = private_abx, mushra = private_mushra)
    answer_path = joinpath(dir, "answer_key.json")
    write(answer_path, json_encode(key) * "\n")
    chmod(answer_path, 0o600)
    write(joinpath(dir, "manifest.json"), json_encode(manifest) * "\n")
    return (; manifest, key)
end

function check_binomial(k, n, p)
    k isa Integer && n isa Integer && 0 <= k <= n && 0 < p < 1 ||
        throw(ArgumentError("invalid binomial parameters"))
end

lgamma(x) = ccall((:lgamma, Base.Math.libm), Cdouble, (Cdouble,), x)

"""Exact one-sided probability of at least `k` hits out of `n`."""
function binomial_p_value(k, n; p0 = 0.5)
    check_binomial(k, n, p0)
    k == 0 && return 1.0
    lp, lq = log(p0), log1p(-p0)
    mode = clamp(floor(Int, (n + 1) * p0), k, n)
    logmass(j) = lgamma(n + 1) - lgamma(j + 1) - lgamma(n - j + 1) + j*lp + (n-j)*lq
    m = logmass(mode)
    return min(1.0, exp(m + log(sum(j -> exp(logmass(j) - m), k:n))))
end

function bisect_probability(f, target)
    lo, hi = 0.0, 1.0
    for _ in 1:60
        mid = (lo + hi) / 2
        f(mid) < target ? (lo = mid) : (hi = mid)
    end
    return (lo + hi) / 2
end

"""Exact two-sided confidence interval obtained by inverting binomial tails."""
function clopper_pearson_ci(k, n; alpha = 0.05)
    check_binomial(k, n, alpha)
    lo = k == 0 ? 0.0 : bisect_probability(p -> binomial_p_value(k, n; p0 = p), alpha/2)
    hi = k == n ? 1.0 : 1 - bisect_probability(p -> binomial_p_value(n-k, n; p0 = p), alpha/2)
    return (; lo, hi)
end

function wilcoxon_signed_rank(x, y)
    length(x) == length(y) || throw(ArgumentError("paired samples must have equal lengths"))
    d = Float64.(x .- y)
    all(isfinite, d) || throw(ArgumentError("paired samples must be finite"))
    median_diff = isempty(d) ? NaN : median(d)
    d = filter(!iszero, d)
    n_nonzero = n = length(d)
    n == 0 && return (; n_nonzero, median_diff, w_plus = 0.0, p_value = 1.0)
    r = ranks(abs.(d))
    w_plus = sum(r[d .> 0])
    center = sum(r) / 2
    distance = abs(w_plus - center)
    if n <= 20
        # Enumerate signed assignments in Gray-code order. Doubled ranks are integers.
        weights = round.(Int, 2r)
        limit = round(Int, 2distance)
        total = sum(weights)
        count_extreme = 0
        w = 0
        for i in 0:(1 << n)-1
            if i != 0
                bit = trailing_zeros(i)
                gray = i ⊻ (i >> 1)
                w += isodd(gray >> bit) ? weights[bit+1] : -weights[bit+1]
            end
            count_extreme += abs(2w - total) >= 2limit
        end
        p_value = count_extreme / (1 << n)
    else
        # Sum of squared midranks gives the variance with the tie correction.
        z = max(0.0, distance - 0.5) / sqrt(sum(abs2, r) / 4)
        p_value = ccall((:erfc, Base.Math.libm), Cdouble, (Cdouble,), z / sqrt(2))
    end
    return (; n_nonzero, median_diff, w_plus, p_value)
end

getfieldvalue(x::AbstractDict, k) = x[string(k)]
getfieldvalue(x, k) = getproperty(x, k)
read_key(dir) = json_parse(read(joinpath(dir, "answer_key.json"), String))

function hit_summary(hits)
    k, n = count(hits), length(hits)
    return (; hits = k, trials = n, p_value = binomial_p_value(k, n),
            ci = clopper_pearson_ci(k, n))
end

function score_abx(dir, responses)
    key = read_key(dir)["abx"]
    registers, models = Dict{String,Vector{Bool}}(), Dict{String,Vector{Bool}}()
    hits = Bool[]
    for response in responses
        trial = key[getfieldvalue(response, :trial)]
        choice = lowercase(getfieldvalue(response, :choice))
        choice in ("a", "b") || throw(ArgumentError("ABX choice must be a or b"))
        hit = choice == trial["choice"]
        push!(hits, hit)
        push!(get!(registers, trial["register"], Bool[]), hit)
        push!(get!(models, trial["model"], Bool[]), hit)
    end
    return (; total_trials = length(hits), total_hits = count(hits), overall = hit_summary(hits),
        per_register = Dict(k => hit_summary(v) for (k,v) in registers),
        per_model = Dict(k => hit_summary(v) for (k,v) in models))
end

function rating_summary(v, rng, n_boot)
    boot = sort!([avg(v[rand(rng, 1:length(v), length(v))]) for _ in 1:n_boot])
    return (; n = length(v), median = median(v), mean = avg(v),
            ci = (; lo = quantile(boot, 0.025), hi = quantile(boot, 0.975)))
end

function score_mushra(dir, responses; seed = 20261210, n_boot = 2000, ref_threshold = 90)
    n_boot > 0 || throw(ArgumentError("at least one bootstrap replicate is required"))
    key = read_key(dir)["mushra"]
    rng = MersenneTwister(seed)
    warnings = String[]
    block_scores = Dict{String,Dict{String,Vector{Float64}}}()
    systems = Dict{String,Vector{Float64}}()
    datasets = Dict{String,Dict{String,Vector{Float64}}}()
    paired = Dict{Tuple{String,String},Tuple{Vector{Float64},Vector{Float64}}}()
    for response in responses
        id = getfieldvalue(response, :block)
        block = key[id]
        mapping = block["systems"]
        raw = getfieldvalue(response, :ratings)
        Set(keys(raw)) == Set(keys(mapping)) || throw(ArgumentError("incomplete or unknown labels for $id"))
        scores = get!(block_scores, id, Dict{String,Vector{Float64}}())
        dataset = get!(datasets, block["dataset"], Dict{String,Vector{Float64}}())
        ratings = Dict{String,Float64}()
        for label in sort!(collect(keys(mapping)))
            s, v = mapping[label], raw[label]
            v isa Real && !(v isa Bool) && 0 <= v <= 100 ||
                throw(ArgumentError("MUSHRA rating must be between 0 and 100"))
            if s == "reference" && v < ref_threshold
                listener = getfieldvalue(response, :listener)
                push!(warnings, "$listener, $id: hidden reference rated $v")
            end
            ratings[s] = v
            for (bucket, name) in ((scores, label), (systems, s), (dataset, s))
                push!(get!(bucket, name, Float64[]), v)
            end
        end
        names = sort!(collect(keys(ratings)))
        for (i, a) in enumerate(names), b in names[i+1:end]
            x, y = get!(paired, (a,b), (Float64[], Float64[]))
            push!(x, ratings[a])
            push!(y, ratings[b])
        end
    end
    summarize(bucket) = Dict(k => rating_summary(bucket[k], rng, n_boot) for k in sort!(collect(keys(bucket))))
    blocks = map(sort!(collect(keys(block_scores)))) do id
        stats = summarize(block_scores[id])
        return (; id, medians = Dict(k => v.median for (k,v) in stats),
                means = Dict(k => v.mean for (k,v) in stats), cis = Dict(k => v.ci for (k,v) in stats))
    end
    pairwise = [(; a, b, wilcoxon_signed_rank(paired[(a,b)]...)...)
                for (a,b) in sort!(collect(keys(paired)))]
    return (; blocks, systems = summarize(systems),
            per_dataset = Dict(k => summarize(datasets[k]) for k in sort!(collect(keys(datasets)))),
            pairwise, warnings)
end

md_cell(s) = replace(string(s), "|" => "\\|", "<" => "&lt;", ">" => "&gt;", r"[\r\n]+" => " ")

function render_report_markdown(dir, abx, mushra)
    run_id = md_cell(read_key(dir)["run_id"])
    return sprint() do io
        println(io, "---\ntitle: T-022 listening test report\n---\n# T-022 listening test report\n\nPack `$run_id`.\n")
        println(io, "## ABX\n\n| Group | Hits | Trials | One-sided p | 95% CI |\n| --- | ---: | ---: | ---: | --- |")
        for (label, row) in [("Overall", abx.overall); sort!(collect(abx.per_register); by = first);
                            sort!(collect(abx.per_model); by = first)]
            @printf(io, "| %s | %d | %d | %.5g | %.3f–%.3f |\n",
                    md_cell(label), row.hits, row.trials, row.p_value, row.ci.lo, row.ci.hi)
        end
        println(io, "\n## MUSHRA\n\n| Dataset | System | Ratings | Median | Mean | Mean 95% bootstrap CI |\n| --- | --- | ---: | ---: | ---: | --- |")
        for (dataset, rows) in sort!(collect(mushra.per_dataset); by = first),
                (name, row) in sort!(collect(rows); by = first)
            @printf(io, "| %s | %s | %d | %.1f | %.1f | %.1f–%.1f |\n",
                    md_cell(dataset), md_cell(name), row.n, row.median, row.mean, row.ci.lo, row.ci.hi)
        end
        println(io, "\n### Paired Wilcoxon signed-rank\n\n| System A | System B | Nonzero pairs | Median A − B | Two-sided p |\n| --- | --- | ---: | ---: | ---: |")
        for p in mushra.pairwise
            @printf(io, "| %s | %s | %d | %.1f | %.5g |\n",
                    md_cell(p.a), md_cell(p.b), p.n_nonzero, p.median_diff, p.p_value)
        end
        if !isempty(mushra.warnings)
            println(io, "\n### Hidden reference ratings\n")
            foreach(w -> println(io, "- ", md_cell(w)), mushra.warnings)
        end
    end
end
