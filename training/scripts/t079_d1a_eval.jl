#!/usr/bin/env julia
include("t079_ssm_feasibility.jl")

const PACK = joinpath(ROOT, "data/t079")
const PARAMS = joinpath(ROOT, "spikes/modal-bench/data/t079-params.txt")
const FRAMES = 115200
const CONFIGS = ("f16_t076early", "f16_early24", "f16long_early24",
                 "f16long_t076early", "f8_early24")

function lines79(name, fs)
    startswith(name,"f8") && return delays(8,fs)
    startswith(name,"f16long") || return delays(16,fs)
    m = Int[]
    for (i,t) in enumerate(range(0.016,0.103,length=16))
        k = round(Int,fs*(t+0.00094sinpi((i-1)*0.763)))
        while any(x -> gcd(x,k)>1,m)
            k += 1
        end
        push!(m,k)
    end
    return m
end

# Grid search over pole and Nyquist/DC ratio. Solve DC analytically at each point.
function wallfit(target)
    best = Inf
    params = nothing
    z = cispi.(-2 .* collect(CENTRES) ./ RATE)
    for fc in 500:100:6000, hf in 0.01:0.01:1
        b,c,e = shelf(fc,RATE,hf,false)
        h = abs.((b .+ c .* z) ./ (1 .+ e .* z))
        dc = min(1.,dot(h,target)/dot(h,h))
        err = sum(abs2,dc*h-target)
        if err < best
            params = (dc,hf,fc)
            best = err
        end
    end
    return params
end

function taps79(pair)
    images = model_image_geometry(SOURCE,DIMENSIONS; third_order=false)
    @assert length(images)==24
    # Zero logit gives exactly half the unit path gain.
    scene = mic_scene(pair,[Mic.ImageSource(i.position,0.) for i in images])
    l,r = Mic.coefficients(scene)
    walls = sigmoid.(reshape(selected_parameters()[2],6,8))
    map(enumerate(images)) do (j,image)
        a,b = l.paths[j+1],r.paths[j+1]
        @assert min(a.delay,b.delay) >= Mic.LATENCY
        target = [reflection_gain(view(walls,:,k),image.walls) for k in 1:8]
        (a.delay/RATE,b.delay/RATE,2a.gain,2b.gain,wallfit(target)...)
    end
end

function early79(taps,fs,len; offline=true)
    out = zeros(len,2)
    ring = zeros(nextpow(2,ceil(Int,maximum(t->max(t[1],t[2]),taps)*fs)+Mic.LATENCY+2))
    mask = length(ring)-1
    # Process each tap against the same mono impulse history.
    filters = map(Iterators.product(taps,1:2)) do (t,c)
        d = fs*t[c]+(offline ? Mic.LATENCY : 0)
        b,h,e = shelf(t[7],fs,t[6],false)
        @assert abs(e)<1 && 0<t[5]<=1 && 0<t[6]<=1
        (floor(Int,d),d-floor(d),t[c+2]*t[5],b,h,e)
    end
    state = zeros(size(filters))
    @inbounds for i in 0:len-1
        ring[(i&mask)+1] = i==0
        for c in 1:2, j in eachindex(taps)
            lag,w,g,b,h,e = filters[j,c]
            x = g*((1-w)*ring[((i-lag)&mask)+1]+w*ring[((i-lag-1)&mask)+1])
            y = b*x+state[j,c]
            state[j,c] = h*x-e*y
            out[i+1,c] += y
        end
    end
    return out
end

function band_energy_db(pred, target)
    [10 * log10(max(sum(abs2, view(pred, :, b, c)), 1e-300) /
                max(sum(abs2, view(target, :, b, c)), 1e-300))
     for b in 1:8, c in 1:2]
end

function fitpack()
    BLAS.set_num_threads(1)
    a,b = data79.(PLACEMENTS[1:2])
    len = size(a.full,1)
    target = bands79(a.full)
    direct = Mic.render(a.scene,impulse(len))
    taps = taps79(PLACEMENTS[1])
    sparse = direct+early79(taps,RATE,len)
    fits = Dict{String,Vector{Float64}}()
    for name in CONFIGS
        println("fitting ",name)
        m = lines79(name,RATE)
        render = p -> fdn(p,m,RATE,len)
        init = if name=="f16long_t076early"
            fits["f16long_early24"]
        elseif name=="f16_early24"
            fits["f16_t076early"]
        else
            fit79(bands79(a.wet),zero(a.early),render,START79)
        end
        early = endswith(name,"_early24") ? sparse : a.early
        fits[name] = fit79(target,early,render,init;normalized=true)
        open(joinpath(PACK,"fits.txt"),"w") do io
            for key in CONFIGS
                haskey(fits,key) && println(io,key," ",join(fits[key]," "))
            end
        end
        flush(stdout)
    end
    return a,b,fits
end

function reference79(name,fits,taps)
    x = early79(taps,RATE,FRAMES)
    name=="early24" && return x
    return x+fdn(fits[name],lines79(name,RATE),RATE,FRAMES)
end

function export79(fits,taps)
    mkpath(dirname(PARAMS))
    open(PARAMS,"w") do io
        println(io,"# params name p1..p15")
        for key in CONFIGS
            println(io,"params ",key," ",join(fits[key]," "))
        end
        println(io,"# tap delay_l_sec delay_r_sec gain_l gain_r dc hf fc_hz")
        for t in taps
            println(io,"tap ",join(t," "))
        end
        println(io,"# 48000 Hz, 115200 frames, offline. sample name zero_based_index L R")
        for key in ("early24","f16_early24","f16long_early24","f8_early24")
            x = reference79(key,fits,taps)
            println(io,"energy ",key," ",sum(abs2,x))
            for i in [sortperm(vec(maximum(abs.(x),dims=2)),rev=true)[1:6];
                      1368;1467;2312;4127;5102;7900;12000;25000;48000;110000]
                println(io,"sample ",key," ",i-1," ",x[i,1]," ",x[i,2])
            end
        end
    end
end

function evaluate79(a,b,fits,taps)
    target = bands79(a.full)
    function paths(data,pair)
        direct = Mic.render(data.scene,impulse(size(data.full,1)))
        sparse = early79(taps79(pair),RATE,size(direct,1))
        (;direct,sparse)
    end
    pa,pb = paths(a,PLACEMENTS[1]),paths(b,PLACEMENTS[2])
    kernels = Dict("conv"=>a.full-pa.direct)
    scores79("early24",bands79(a.early),pa.direct+pa.sparse,pa.sparse,a.scene)
    early_ref = bands79(pa.sparse)
    for fs in RATES79
        ye = early79(taps, fs, round(Int, size(pa.sparse, 1) * fs / RATE))
        be = bands79(ye, fs)
        # Scale band energy by fs/RATE (unit Kronecker delta PSD scales as 1/fs).
        # Bands 1-7 are fixed-Hz octaves; band 8 is highpass above 5657 Hz to fs/2.
        ed = [10 * log10(max(sum(abs2, view(be, :, b, c)) * (fs / RATE), 1e-300) /
                         max(sum(abs2, view(early_ref, :, b, c)), 1e-300))
              for b in 1:8, c in 1:2]
        for c in 1:2
            println("early24-rate-db ", Int(fs), " ", c, " ", join(round.(ed[:, c], digits=3), " "))
        end
    end
    for name in ("conv",CONFIGS...)
        sparse = endswith(name,"_early24")
        m = lines79(name,RATE)
        for (label,data,path) in (("A",a,pa),("B",b,pb))
            late = name=="conv" ? data.wet :
                   fdn(fits[name],m,RATE,size(data.full,1))*(data.r0/a.r0)
            full = (sparse ? path.direct+path.sparse : data.early)+late
            scores79("$name-$label",data.ref,full,late,data.scene)
            label=="B" && continue
            kernels[name] = full-path.direct
            scores79("$name-full",target,full,late,a.scene)
            bed = band_energy_db(bands79(full), target)
            for c in 1:2
                println("band-energy-db ", name, " ", c, " ", join(round.(bed[:, c], digits=3), " "))
            end
            density = name=="conv" ? Room.response_length(selected_parameters()[3],RATE)/RATE : sum(m)/RATE
            quality(name,late,f->density)
            name=="conv" && continue
            t = times79(late,RATE)
            if startswith(name,"f16long")
                @assert density*3log(10)/(pi*mean(t[2,:]))>1.1
            end
            for fs in RATES79
                lengths = lines79(name,fs)
                println("passivity ",name)
                checkloop(fits[name],lengths,fs)
                y = fdn(fits[name],lengths,fs,round(Int,size(late,1)*fs/RATE))
                drift = 100 .* (times79(y,fs)./t .- 1)
                for c in 1:2
                    println("full-drift ",name," ",Int(fs)," ",c," ",join(round.(drift[:,c],digits=3)," "))
                end
            end
        end
    end
    return kernels
end

# Format 0, 500 PPQN at default tempo (1 ms ticks).
function bassmidi(file)
    track = IOBuffer()
    function event(dt,bytes...)
        @assert 0<=dt<16384
        dt>=128 && write(track,UInt8(128+(dt>>7)))
        write(track,UInt8(dt&127),UInt8[bytes...])
    end
    gap = 0
    for (key,duration) in zip((21,24,30,36,43),(200,1400,220,1400,300))
        event(gap,0x90,key,95)
        event(duration,0x80,key,0)
        gap = 2200-duration
    end
    for (status,dt) in ((0x90,gap),(0x80,1500))
        for key in (24,31,36,40)
            event(dt,status,key,80)
            dt = 0
        end
    end
    event(3000,0xff,0x2f,0)
    bytes = take!(track)
    open(file,"w") do io
        write(io,"MThd",hton(UInt32(6)),hton.(UInt16[0,1,500]),"MTrk",hton(UInt32(length(bytes))),bytes)
    end
end

function mix79(x,h)
    len = size(x,1)+size(h,1)
    n = nextpow(2,len)
    mono = rfft([vec(mean(x,dims=2)); zeros(n-size(x,1))])
    out = zeros(len,2)
    for c in 1:2
        out[:,c] = irfft(mono .* rfft([h[:,c];zeros(n-size(h,1))]),n)[1:len]
    end
    out[Mic.LATENCY .+ axes(x,1),:] .+= x
    out[end-2399:end,:] .*= (2400:-1:1)./2400
    return out
end

rms79(x) = sqrt(mean(abs2,x))
function listen79(io,kernels)
    dry = mkpath(joinpath(PACK,"dry"))
    pairs = mkpath(joinpath(PACK,"pairs"))
    pairs_eq = mkpath(joinpath(PACK,"pairs_equal_direct"))
    bassmidi(joinpath(dry,"bass_check.mid"))
    println(io,"# T-079 listening pack\n\n48 kHz stereo PCM24. A then 600 ms silence then B. Unity wet, 24-frame dry delay. `pairs/` uses a common stereo RMS target per piece (lowered as needed for a −1 dBFS ceiling); `direct_offset_dB` shows the resulting direct-piano level shift vs `conv`. `pairs_equal_direct/` applies one shared gain across all variants of a piece (identical direct-piano level, capped at −1 dBFS). Levels before quantization. Extended room mixes use a 50 ms fade. F8 uses 16–56 ms targets (0.288 s total delay, matching T-079 §4–§5).\n")
    println(io,"Piece | Room | RMS | peak dBFS | RMS gain vs raw conv | applied gain | direct offset vs conv (dB)\n---|---|---:|---:|---:|---:|---:")
    exe = joinpath(ROOT,"target/release/instruments-demos")
    for piece in ("bass_check","test_velocity_register","ballad")
        midi = piece=="bass_check" ? joinpath(dry,"bass_check.mid") :
               joinpath(ROOT,"demos/midi",replace(piece,"_"=>"-")*".mid")
        run(`$exe measure $midi $dry`)
        file = joinpath(dry,piece*".wav")
        mv(joinpath(dry,"render.wav"),file;force=true)
        mv(joinpath(dry,"events.csv"),joinpath(dry,piece*".csv");force=true)
        x,fs = Wav.read_wav(file)
        @assert fs==RATE && size(x,2)==2
        if piece=="bass_check"
            # Measure adds a fixed four seconds after end-of-track.
            x = x[1:744000,:]
            x[end-2399:end,:] .*= (2400:-1:1)./2400
            Wav.write_wav(file,x,fs)
            x,_ = Wav.read_wav(file)
        end
        folder = mkpath(joinpath(PACK,piece))
        names = ("conv","f16_t076early","f16_early24","f16long_early24","f8_early24")
        raw_clips = Dict(k=>mix79(x,kernels[k]) for k in names)
        base = rms79(raw_clips["conv"])
        cap = minimum(10^(-1/20)*rms79(y)/maximum(abs,y) for y in values(raw_clips))
        conv_gain = min(base,cap)/base
        clips = Dict{String,Matrix{Float64}}()
        for k in names
            y = copy(raw_clips[k])
            gain = min(base,cap)/rms79(y)
            matchgain = base/rms79(y)
            y .*= gain
            clips[k] = y
            direct_offset = 20log10(gain/conv_gain)
            println(io,join((piece,k,rms79(y),20log10(maximum(abs,y)),matchgain,gain,round(direct_offset,digits=3))," | "))
            Wav.write_wav(joinpath(folder,k*".wav"),y,fs)
        end
        pair(dir,dict,a,b,suffix) = Wav.write_wav(joinpath(dir,piece*"_"*suffix*".wav"),
                                                  [dict[a];zeros(28800,2);dict[b]],fs)
        for k in names[2:end]
            pair(pairs,clips,"conv",k,"conv_vs_"*k)
        end
        piece!="bass_check" && pair(pairs,clips,"f16_t076early","f16_early24","f16_t076early_vs_early24")
        piece!="test_velocity_register" && pair(pairs,clips,"f16_early24","f16long_early24","f16_058s_vs_f16_095s")
        # Equal-direct-level comparison pairs (one shared gain across all variants).
        if piece != "test_velocity_register"
            eq_gain = min(1., 10^(-1/20) / maximum(maximum(abs, y) for y in values(raw_clips)))
            eq_clips = Dict(k => raw_clips[k] .* eq_gain for k in names)
            for k in names[2:end]
                pair(pairs_eq,eq_clips,"conv",k,"conv_vs_"*k)
            end
            pair(pairs_eq,eq_clips,"f16_early24","f16long_early24","f16_058s_vs_f16_095s")
        end
    end
end

function check79(dir)
    fits = Dict(split(s)[2]=>parse.(Float64,split(s)[3:end])
                for s in readlines(PARAMS) if startswith(s,"params "))
    taps = taps79(PLACEMENTS[1])
    worst = 0.
    println("case max_abs rms_error tail_sig_rms tail_err_rms worst_T60_pct")
    for key in ("f16_f32","f16_mixed","f16_f64","f16long_f32","f8_f32","early24_f32","early24_f64")
        family = first(split(key,"_"))
        ref = reference79(family=="early24" ? family : family*"_early24",fits,taps)
        bytes = read(joinpath(dir,key*".bin"))
        y = permutedims(reshape(ltoh.(reinterpret(Float64,bytes)),2,FRAMES))
        diff = y-ref
        delta = 100 .* (times79(y,RATE)./times79(ref,RATE) .- 1)
        worst = max(worst,maximum(abs,delta))
        @printf("%s %.8g %.8g %.8g %.8g %.8g\n",key,maximum(abs,diff),rms79(diff),rms79(y[96001:112800,:]),rms79(diff[96001:112800,:]),maximum(abs,delta))
        for c in 1:2
            println("delta ",key," ",c," ",join(delta[:,c]," "))
        end
    end
    @assert worst < 1
end

function main79(args)
    if length(args)==2 && first(args)=="check-rust-ir"
        return check79(args[2])
    end
    args==["fit-and-render"] || error("fit-and-render | check-rust-ir DIR")
    mkpath(PACK)
    a,b,fits = fitpack()
    taps = taps79(PLACEMENTS[1])
    export79(fits,taps)
    log = joinpath(PACK,"acoustics.txt")
    kernels = open(log,"w") do stream
        redirect_stdout(stream) do
            evaluate79(a,b,fits,taps)
        end
    end
    print(read(log,String))
    open(joinpath(PACK,"README.md"),"w") do io
        listen79(io,kernels)
        println(io,"\n## Acoustic scores\n\nFull compares against T-076 A, A/B against Allen–Berkley. Scores give pass counts and worst errors for T60 (%), curve RMS (dB), C50 (dB), then absolute late correlation. Band rows give channel, Hz, reference and predicted seconds and errors. Density rows give modes/Hz and overlap. Ripple gives standard deviation, P05, P95 and span (dB). NED at 50/100/200/500 ms then correlation. Drift is percent by octave for the jointly fitted late tail.\n\n```")
        println(io,read(log,String),"```")
    end
end

abspath(PROGRAM_FILE) == (@__FILE__) && main79(ARGS)
