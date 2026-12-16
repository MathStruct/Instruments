# julia --project=training training/scripts/t079_ssm_feasibility.jl
include("t076_room.jl") # guarded CLI
using FFTW, Random, Statistics

const FLOOR79 = 3log(10.)/20
const RATES79 = (44100., RATE, 96000., 192000.)
const CUTS = (100, 125, 300, 800, 2200, 5600)
const EQ = (88,125,250,500,2000,4000,5657)

function delays(n, fs)
    m = Int[]
    for (i,t) in enumerate(range(0.016,0.056,length=n))
        t += 0.00094*sinpi((i-1)*0.763)
        k = round(Int,t*fs)
        while any(x -> gcd(x,k)>1,m)
            k += 1
        end
        push!(m,k)
    end
    return m
end

function shelf(f, fs, g, low)
    f >= 0.45fs && return (1.,0.,0.)
    t = tanpi(f/fs)
    a,b = low ? (g*t,1.) : (t,g)
    return ((a+b)/(1+t),(a-b)/(1+t),(t-1)/(1+t))
end

function section(k, fs, gain)
    f = EQ[k]
    if k == 1 || k == 7
        b,c,e = shelf(f,fs,gain,k==1)
        return (b,c,0.,e,0.)
    end
    f >= 0.45fs && return (1.,0.,0.,0.,0.)
    a = sqrt(gain)
    s,c = sincospi(2f/fs)
    h = s/2
    d = 1+h/a
    return ((1+h*a)/d,-2c/d,(1-h*a)/d,-2c/d,(1-h/a)/d)
end

function coefficients!(coef, p, m, fs)
    for i in eachindex(m)
        t = m[i]/fs
        coef[1,i] = exp(-(FLOOR79+Room.softplus(p[1]))*t)
        for k in 1:6
            g = exp(-Room.softplus(p[k+1])*t)
            q = shelf(CUTS[k],fs,g,k==1)
            for j in 1:3
                coef[3k+j-2,i] = q[j]
            end
        end
    end
    return nothing
end

function checkloop(p,m,fs)
    a = zeros(19,length(m))
    coefficients!(a,p,m,fs)
    peak = pole = 0.
    for i in eachindex(m)
        z = cispi.(-range(0,1,length=4096))
        h = fill(complex(a[1,i]),length(z))
        for k in 1:6
            b,c,e = a[3k-1:3k+1,i]
            h .*= (b .+ z.*c)./(1 .+ z.*e)
            pole = max(pole,abs(e))
        end
        peak = max(peak,maximum(abs,h))
    end
    bound = maximum(a[1,:])
    @assert peak <= bound+1e-10 && bound < 1 && pole < 1
    @printf("loop %d %d %d %.9f %.9f %.9f\n",length(m),fs,sum(m),peak,bound,pole)
end

# Stereo sign masks with L·R = 0 and (L·b)(R·b) = 0 for alternating injection b.
stereo_masks(n) = n == 16 ? (0x596a, 0x3ca6) : (0x000f, 0x0033)

# Block offline storage of past writes simplifies differentiation.
function fdn!(out,p,m,fs,diffuse)
    n = length(m)
    len = size(out,1)
    lmask, rmask = stereo_masks(n)
    a = zeros(19,n)
    coefficients!(a,p,m,fs)
    x = zeros(len)
    x[1+Mic.LATENCY+round(Int,0.012fs)] = Room.softplus(p[15])
    @inbounds for k in 1:7
        b,c,d,e,f = section(k,fs,exp(p[7+k]))
        u = v = 0.
        for j in 1:len
            y = b*x[j]+u
            u = c*x[j]-e*y+v
            v = d*x[j]-f*y
            x[j] = y
        end
    end
    if diffuse
        for t in (0.00131,0.00287,0.00523)
            lag = round(Int,t*fs)
            buf = zeros(len+lag)
            @inbounds for j in 1:len
                y = buf[j]-0.65*x[j]
                buf[j+lag] = x[j]+0.65y
                x[j] = y
            end
        end
    end
    history = zeros(n,len+m[end])
    state = zeros(6,n)
    w = zeros(n)
    scale = inv(sqrt(Float64(n)))
    @inbounds for j in 1:len
        l = r = 0.
        for i in 1:n
            y = history[i,j]
            l += isodd(lmask >> (i-1)) ? y : -y
            r += isodd(rmask >> (i-1)) ? y : -y
            y *= a[1,i]
            for k in 1:6
                b = 3k-1
                z = a[b,i]*y+state[k,i]
                state[k,i] = a[b+1,i]*y-a[b+2,i]*z
                y = z
            end
            w[i] = y
        end
        out[j,1] = l
        out[j,2] = r
        h = 1
        while h<n
            for b in 1:2h:n, i in b:b+h-1
                w[i],w[i+h] = w[i]+w[i+h],w[i]-w[i+h]
            end
            h *= 2
        end
        for i in 1:n
            history[i,j+m[i]] = scale*(w[i]+(isodd(i) ? x[j] : -x[j]))
        end
    end
    return nothing
end

function fdn(p,m,fs,len,diffuse=true)
    out = zeros(len,2)
    fdn!(out,p,m,fs,diffuse)
    return out
end

const START79 = [3.,-2.,2.,2.,2.,3.,7.,zeros(7)...,-2.]

function diagonal_basis(m,len)
    rng = Xoshiro(79)
    basis = zeros(len,2,8)
    for (b,f) in enumerate(CENTRES), i in 1:m÷8
        freq = f*(1+(i-1+rand(rng))/(m÷8))/sqrt(2)
        z = cispi(2freq/RATE)
        phase = cispi(2rand(rng))/sqrt(m÷8)
        for c in 1:2
            y = c==1 ? phase : im*phase
            @inbounds for j in Mic.LATENCY+round(Int,0.028RATE)+1:len
                basis[j,c,b] += real(y)
                y *= z
            end
        end
    end
    return basis
end

# Shared decay and residue magnitude within each octave.
function diagonal79(p,basis)
    out = zeros(size(basis)[1:2])
    for b in 1:8
        r = exp(-(FLOOR79+Room.softplus(p[b]))/RATE)
        @assert r<1
        for c in 1:2
            g = exp(p[b+8])
            @inbounds for i in Mic.LATENCY+round(Int,0.028RATE)+1:size(out,1)
                out[i,c] += g*basis[i,c,b]
                g *= r
            end
        end
    end
    return out
end

bands79(x,fs=RATE) = analyse(condition_source!(copy(x),source_highpass(fs)),Room.crossover_bank(fs))
rho79(x) = abs(cor(x[:,1],x[:,2]))
function fit79(target,early,render,p0; adlines=nothing, normalized=false)
    windows = curve_windows(target;step=96)
    # For complete responses include the normalized curves used in scoring.
    # Fixed target -5 to -35 dB windows keep the slope penalty differentiable
    # away from its hinge. Final scoring still refinds both crossings.
    slopes = map(windows) do w
        db = w.target .- w.target[1]
        span = findfirst(<=(-5.),db):findlast(>=(-35.),db)
        axis = span .- mean(span)
        (span, axis .* (sqrt(length(db))/dot(axis,db[span])))
    end
    function residual(p)
        local err = curve_residual(bands79(early+render(p)),windows)
        normalized || return err
        shape = similar(err)
        i = 1
        penalties = Float64[]
        for (w,(span,weights)) in zip(windows,slopes)
            j = i + length(w.indices) - 1
            @views shape[i:j] .= err[i:j] .- err[i]
            part = view(shape,i:j)
            push!(penalties, 60max(0.,abs(dot(weights,view(part,span)))-0.07),
                  6max(0.,norm(part)-1.3))
            i = j + 1
        end
        return [err; 2 .* shape; penalties]
    end
    function jac(p)
        base = residual(p)
        j = zeros(length(base),length(p))
        Threads.@threads for k in eachindex(p)
            q = copy(p)
            q[k] += 1e-5
            j[:,k] = (residual(q)-base)/1e-5
        end
        return j
    end
    if !isnothing(adlines)
        base = bands79(early+render(p0))
        ad_err = curve_residual(base,windows)
        ga,gn = zeros(length(p0)),zeros(length(p0))
        for k in eachindex(p0)
            d = zeros(length(p0))
            d[k] = 1.
            y,dy = similar(early),similar(early)
            autodiff(Forward,fdn!,Const,Duplicated(y,dy),Duplicated(p0,d),
                     Const(adlines),Const(RATE),Const(true))
            ga[k] = 2dot(ad_err,curve_residual(base,windows;tangent=bands79(dy)))
            h = 1e-5
            gn[k] = (sum(abs2,residual(p0+h*d))-sum(abs2,residual(p0-h*d)))/(2h)
        end
        rel = norm(ga-gn)/norm(gn)
        println("AD ",length(adlines)," ",rel," max component ",maximum(abs.((ga-gn)./gn)))
        @assert rel<1e-4
    end
    fit = @time least_squares(residual,jac,p0;iterations=24,max_step=1.5)
    println("fit ",fit.termination," ",fit.iteration," ",round.(fit.raw,digits=5))
    return fit.raw
end

function scores79(label,target,x,wet,scene)
    bands = bands79(x)
    direct = Mic.coefficients(scene)
    results = [score(target,bands,Mic.LATENCY+direct[c].paths[1].delay,b,c) for b in 1:8,c in 1:2]
    s = summarise_scores(results)
    counts = [count(v->score_flags(v)[k],results) for k in (1,3,2)]
    @printf("scores %s %d %d %d %.3f %.3f %.3f %.4f\n",label,counts...,s.t60,s.curve,s.c50,rho79(wet))
    for c in 1:2,b in 1:8
        v = results[b,c]
        @printf("band %s %d %d %.4f %.4f %.3f %.3f %.3f\n",label,c,CENTRES[b],v.t_a,v.t_p,v.t_error,v.rms,v.c_error)
    end
    flush(stdout)
end

function times79(x,fs)
    a = bands79(x,fs)
    return [Room.band_t60(view(a,:,b,c),fs) for b in 1:8,c in 1:2]
end

function quality(label,x,density)
    t = times79(x,RATE)
    for b in (2,5,7)
        f = CENTRES[b]
        d = density(f)
        println("density ",label," ",f," ",round(d,digits=5)," ",
                round(d*3log(10)/(pi*mean(t[b,:])),digits=5))
    end
    for c in 1:2
        y = x[:,c]
        db = 20log10.(abs.(rfft(y)))
        freq = (0:length(db)-1)*RATE/length(y)
        for f in (500,1000,2000)
            v = db[f/sqrt(2) .<= freq .< f*sqrt(2)]
            lo,hi = quantile(v,[.05,.95])
            @printf("ripple %s %d %d %.3f %.3f %.3f %.3f\n",label,c,f,std(v),lo,hi,hi-lo)
        end
        vals = map((50,100,200,500)) do ms
            w = y[48ms-479:48ms+480]
            threshold = sqrt(mean(abs2,w))
            count(>(threshold),abs.(w))/960/0.317310508
        end
        @printf("ned %s %d %.3f %.3f %.3f %.3f %.4f\n",label,c,vals...,rho79(x))
    end
end

function data79(pair)
    options,walls,raw = selected_parameters()
    scene = mic_scene(pair,Mic.ImageSource[])
    _,ref,_ = measured_reference(pair,Room.crossover_bank(RATE),source_highpass(RATE))
    dry = impulse(size(ref,1))
    early = render_model(pair,walls,dry,[-Inf;zeros(16)],options)
    full = render_model(pair,walls,dry,raw,options)
    return (;scene,ref,early,full,wet=full-early,r0=Mic.reference_distance(scene))
end

function study79()
    BLAS.set_num_threads(1)
    a,b = data79.(PLACEMENTS[1:2])
    len = size(a.ref,1)
    late,full = bands79(a.wet),bands79(a.full)
    scores79("conv-A",a.ref,a.full,a.wet,a.scene)
    scores79("conv-B",b.ref,b.full,b.wet,b.scene)
    quality("conv",a.wet,f->Room.response_length(selected_parameters()[3],RATE)/RATE)
    for n in (16,8)
        m = delays(n,RATE)
        render = p->fdn(p,m,RATE,len)
        p = fit79(late,zero(a.early),render,START79;adlines=m)
        wet = render(p)
        scores79("F$n-late",late,wet,wet,a.scene)
        quality("F$n",wet,f->sum(m)/RATE)
        plain = fdn(p,m,RATE,len,false)
        quality("plain$n",plain,f->sum(m)/RATE)
        scores79("plain$n",full,a.early+plain,plain,a.scene)
        scores79("diff$n",full,a.early+wet,wet,a.scene)
        t = times79(wet,RATE)
        for fs in RATES79
            lengths = delays(n,fs)
            checkloop(p,lengths,fs)
            y = fdn(p,lengths,fs,round(Int,len*fs/RATE))
            drift = 100 .* (times79(y,fs)./t .- 1)
            for c in 1:2
                println("drift ",n," ",Int(fs)," ",c," ",join(round.(drift[:,c],digits=3)," "))
            end
        end
        q = fit79(full,a.early,render,p;normalized=true)
        y = render(q)
        scores79("F$n-full",full,a.early+y,y,a.scene)
        tf = times79(y,RATE)
        for fs in RATES79
            lengths = delays(n,fs)
            checkloop(q,lengths,fs)
            yf = fdn(q,lengths,fs,round(Int,len*fs/RATE))
            drift = 100 .* (times79(yf,fs)./tf .- 1)
            for c in 1:2
                println("full-drift ",n," ",Int(fs)," ",c," ",join(round.(drift[:,c],digits=3)," "))
            end
        end
        r = fit79(a.ref,a.early,render,q;normalized=true)
        for fs in RATES79
            checkloop(r,delays(n,fs),fs)
        end
        for (name,data) in zip(("A","B"),(a,b))
            yr = fdn(r,m,RATE,size(data.ref,1))*(data.r0/a.r0)
            scores79("F$n-$name",data.ref,data.early+yr,yr,data.scene)
        end
    end
    for m in (64,256)
        basis = diagonal_basis(m,len)
        render = p->diagonal79(p,basis)
        p = fit79(late,zero(a.early),render,[3.,4.,6.,7.,9.,10.,13.,16.,fill(-6.,8)...])
        wet = render(p)
        quality("D$m",wet,f->m/8*sqrt(2)/f)
        scores79("D$m-late",late,wet,wet,a.scene)
        scores79("D$m-full",full,a.early+wet,wet,a.scene)
        scores79("D$m-A",a.ref,a.early+wet,wet,a.scene)
    end
end

abspath(PROGRAM_FILE) == (@__FILE__) && study79()
