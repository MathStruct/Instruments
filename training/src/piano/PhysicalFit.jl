"""Exact single-note sensitivities for the T-061 Salamander fit."""
module PhysicalFit

using ..PhysicalPiano
import ..PhysicalPiano as PP
using ...NoteFit: STFTLoss, stft_loss_grad!
using ...EvalProtocol: SALAMANDER_HELD_OUT_KEYS, SALAMANDER_HELD_OUT_LAYERS
import Optimisers

export T061_HELD_OUT_KEYS, T061_HELD_OUT_LAYERS, T061_TRAIN_KEYS, T061_TRAIN_LAYERS,
    T061_TRAIN_VELOCITIES, assert_no_leakage, NoteGrad, render_single_note_trace,
    backprop_single_note, board_forward_and_grad, note_stft_loss_and_grad,
    PhysicalCurveParam, nparams, pack_physical_param, unpack_physical_model,
    pullback_physical_param, regularization_loss_and_grad, refine_single_note

const T061_HELD_OUT_KEYS = copy(SALAMANDER_HELD_OUT_KEYS)
const T061_HELD_OUT_LAYERS = copy(SALAMANDER_HELD_OUT_LAYERS)
const T061_TRAIN_KEYS = setdiff(21:3:105, T061_HELD_OUT_KEYS)
const T061_TRAIN_LAYERS = [1,2,4,8,12,16]
const T061_TRAIN_VELOCITIES = [13.5,30.5,40.0,60.5,92.5,124.0]
function assert_no_leakage(keys, layers)
    for (xs, domain, excluded) in ((keys,21:107,T061_HELD_OUT_KEYS),(layers,1:16,T061_HELD_OUT_LAYERS))
        !isempty(xs) && allunique(xs) && all(x -> x isa Integer && x in domain && x ∉ excluded,xs) ||
            throw(ArgumentError("invalid or held-out training indices: $xs"))
    end
    nothing
end

mutable struct NoteGrad
    dv_min::Float64
    dv_max::Float64
    dgamma::Float64
    dmass_kg::Float64
    dfelt_k::Float64
    dfelt_p::Float64
    dfelt_alpha::Float64
    dstrike_pos::Float64
    dwidth_ratio::Float64
    dpol_angle::Float64
    duc_felt_scale::Float64
    dmodal_mass_kg::Float64
    dfreq_hz::Array{Float64,3}
    dsigma_int::Array{Float64,3}
    dbridge_gamma::Array{Float64,3}
    dy0::Float64
    ddirect_gain::Vector{Float64}
    dsb_freq_hz::Vector{Float64}
    dsb_sigma::Vector{Float64}
    dsb_bridge_mu::Vector{Float64}
    dout_re::Matrix{Float64}
    dout_im::Matrix{Float64}
end
boardgrad(sb) = (;ddirect_gain=zero(sb.direct_gain), dsb_freq_hz=zero(sb.freq_hz),
    dsb_sigma=zero(sb.sigma), dsb_bridge_mu=zero(sb.bridge_mu), dout_re=zero(sb.out_re),
    dout_im=zero(sb.out_im))
NoteGrad(k,sb) = NoteGrad(ntuple(_->0.,12)...,zero(k.freq_hz),zero(k.sigma_int),
    zero(k.bridge_gamma),0.,values(boardgrad(sb))...)

# Modal state checkpoints are columns. The replay tape has the same layout.
struct History
    sp::Matrix{Float64}
    su::Matrix{Float64}
    bp::Matrix{Float64}
    bu::Matrix{Float64}
    pos::Vector{Float64}
    vel::Vector{Float64}
    contact::BitVector
end
History(b,board,n) = History(zeros(length(b.g),n),zeros(length(b.g),n),
    zeros(length(board.drive),n),zeros(length(board.drive),n),zeros(n),zeros(n),falses(n))
@inline function save!(s,i,b,board)
    @views begin
        s.sp[:,i] .= b.m.p
        s.su[:,i] .= b.m.u
        s.bp[:,i] .= board.m.p
        s.bu[:,i] .= board.m.u
    end
    s.pos[i],s.vel[i],s.contact[i] = b.pos,b.vel,b.contact
end
function restore!(s,i,b,board)
    @views begin
        b.m.p .= s.sp[:,i]
        b.m.u .= s.su[:,i]
        board.m.p .= s.bp[:,i]
        board.m.u .= s.bu[:,i]
    end
    b.pos,b.vel,b.contact = s.pos[i],s.vel[i],s.contact[i]
end
function init(key,sb,law,vel,fs,soft,strings=:coupled)
    st = PhysicalState(PhysicalPianoModel([key],sb,law;strings),fs)
    st.soft = soft
    apply_event!(st,PhysicalEvent(1,PHYS_ON,key.midi,vel))
    board = st.board
    if strings === :uncoupled
        # no bridge admittance: the strings meet no bridge velocity, so the Schur solve of
        # `step!` collapses to `bridge = ff + cross*F` (T-092)
        board = PP.BoardBank(board.m,board.feedback,board.drive,board.re1,board.re2,board.im1,
            board.im2,0.0,board.nc)
    end
    only(st.banks),board
end

# One contact reduces the bridge solve to two scalar Schur complements.
@inline function step!(b,board,direct,h,t,limit)
    m = board.m
    vf = 0.
    @inbounds @simd for j in 1:board.nc
        vf += board.feedback[j]*(m.p[j]+(m.a[j]*m.p[j]+m.b[j]*m.u[j]))
    end
    ff = PP.free_force!(b)
    D = 1+b.Gs*board.Y
    v0 = (vf+board.Y*ff)/D
    F = b.contact ? PP.contact_force(b,h,v0,board.Y/D) : 0.
    b.force = F
    bridge = (ff-b.Gs*vf+b.cross*F)/D
    v = vf+board.Y*bridge
    PP.advance_strings!(b,v)
    if b.contact
        dv = -h*F/b.key.hammer.mass_kg
        b.pos += h*(b.vel+dv/2)
        b.vel += dv
        b.contact = !((F==0 && b.vel<0 && b.pos < -0.002) || t>=limit)
    end
    l,r = PP.advance_board!(board,bridge,direct)
    (;l,r,vf,ff,v0,F,bridge,v)
end
function render_single_note_trace(key,sb,law,vel,n::Int,fs;soft=0.,checkpoint=1024,strings=:coupled)
    n>0 && isfinite(fs) && fs>0 && 0<=vel<=127 && 0<=soft<=1 &&
        checkpoint isa Integer && checkpoint>0 || throw(ArgumentError("invalid note arguments"))
    b,board = init(key,sb,law,vel,fs,soft,strings)
    history = History(b,board,cld(n,checkpoint))
    audio,force = zeros(n,2),zeros(n)
    limit = ceil(Int,0.025fs)
    for t in 1:n
        rem(t-1,checkpoint)==0 && save!(history,cld(t,checkpoint),b,board)
        a = step!(b,board,sb.direct_gain,1/fs,t,limit)
        audio[t,1],audio[t,2],force[t] = a.l,a.r,a.bridge
    end
    (;audio,bridge_force=force,trace=(;key,sb,law,vel,n,fs,soft,checkpoint,history,strings))
end

# Adjoint of the oscillator coefficients, after accumulation across time.
function coeff_pullback(θ,σ,h,da,db,dc,dθ)
    z = tanh(h*σ)
    invden = inv((1+θ^2)*(1+z))
    # a = invden-1, b = -θ*invden, c = h/2*invden
    dd = -(da-θ*db+h/2*dc)*invden^2
    ((dθ-db*invden+dd*2θ*(1+z))*π*h*(1+θ^2),dd*(1+θ^2)*h*(1-z^2))
end
modalgrad(m) = (;p=zero(m.p),u=zero(m.u),θ=zero(m.θ),a=zero(m.a),b=zero(m.b),c=zero(m.c))
function boardadj(board)
    (;m=modalgrad(board.m), drive=zero(board.drive), μ=zero(board.feedback),
      re1=zero(board.re1),re2=zero(board.re2),im1=zero(board.im1),im2=zero(board.im2))
end
@inline function reverse_board!(d,board,g,direct,p,u,F,l,r)
    m = board.m
    g.ddirect_gain[1] += l*F
    g.ddirect_gain[2] += r*F
    dF = l*direct[1]+r*direct[2]
    @inbounds @simd for j in eachindex(p)
        w = p[j]+(m.a[j]*p[j]+m.b[j]*u[j]+board.drive[j]*F)
        mid = u[j]+m.θ[j]*w
        d.re1[j] += l*w
        d.re2[j] += r*w
        d.im1[j] += l*mid
        d.im2[j] += r*mid
        di = l*board.im1[j]+r*board.im2[j]
        du = 2*d.m.u[j]+di
        dw = m.θ[j]*du+l*board.re1[j]+r*board.re2[j]
        dx = 2*d.m.p[j]+dw
        d.m.θ[j] += du*w
        d.m.a[j] += dx*p[j]
        d.m.b[j] += dx*u[j]
        d.drive[j] += dx*F
        dF += dx*board.drive[j]
        d.m.p[j] += dw+dx*m.a[j]
        d.m.u[j] += di+dx*m.b[j]
    end
    dF
end
function finish_board!(g,d,board,sb,fs,dY)
    m = board.m
    for (j,i) in enumerate(findall(<(0.49fs),sb.freq_hz))
        θ = m.θ[j]
        scale = sqrt(1+θ^2)
        coupled = board.feedback[j]>0
        outscale = coupled ? scale : 1.
        dre = (d.re1[j],d.re2[j])
        dim = (d.im1[j],d.im2[j])
        dscale = 0.
        for c in 1:2
            g.dout_re[c,i] += dre[c]*outscale
            g.dout_im[c,i] += dim[c]*outscale
            coupled && (dscale += dre[c]*sb.out_re[c,i]+dim[c]*sb.out_im[c,i])
        end
        drive = d.drive[j]+dY*board.feedback[j]
        dθ = d.m.θ[j]
        if coupled
            μ = d.μ[j]+dY*board.drive[j]+drive*m.c[j]
            g.dsb_bridge_mu[i] += μ*scale
            dscale += μ*sb.bridge_mu[i]
            dc = drive*board.feedback[j]
        else
            dc = drive*(1+θ^2)
            dθ += drive*m.c[j]*2θ
        end
        g.dsb_freq_hz[i],g.dsb_sigma[i] = coeff_pullback(θ,sb.sigma[i],1/fs,
            d.m.a[j],d.m.b[j],dc,dθ+dscale*θ/scale)
    end
end
function board_forward_and_grad(sb,F,dy,fs;checkpoint=1024)
    n = length(F)
    n>0 && checkpoint>0 && fs>0 && isfinite(fs) && size(dy)==(n,2) && all(isfinite,F) &&
        all(isfinite,dy) || throw(ArgumentError("invalid board input"))
    board = PP.BoardBank(sb,fs)
    m = board.m
    g,d = boardgrad(sb),boardadj(board)
    audio,dF = zeros(n,2),zero(float.(F))
    cp = min(checkpoint,n)
    ps,us = ntuple(_->zeros(length(m.p),cld(n,cp)),2)
    pt,ut = ntuple(_->zeros(length(m.p),cp),2)
    @views for t in 1:n
        if rem(t-1,cp)==0
            ps[:,cld(t,cp)] .= m.p
            us[:,cld(t,cp)] .= m.u
        end
        l,r = PP.advance_board!(board,F[t],sb.direct_gain)
        audio[t,1] = l
        audio[t,2] = r
    end
    @views for idx in reverse(axes(ps,2))
        m.p .= ps[:,idx]
        m.u .= us[:,idx]
        start = (idx-1)*cp
        len = min(cp,n-start)
        for i in 1:len
            pt[:,i] .= m.p
            ut[:,i] .= m.u
            PP.advance_board!(board,F[start+i],sb.direct_gain)
        end
        for i in len:-1:1
            t = start+i
            dF[t] = reverse_board!(d,board,g,sb.direct_gain,pt[:,i],ut[:,i],F[t],dy[t,1],dy[t,2])
        end
    end
    finish_board!(g,d,board,sb,fs,0.)
    (;audio,dF_bridge=dF,g...)
end
# With a frozen bridge waveform, radiation is linear. Replay the oscillators
# once against the stereo loss cotangent without storing a modal trajectory.
function board_forward_and_grad(sb,F,L::STFTLoss,R::STFTLoss,fs)
    board = PP.BoardBank(sb,fs)
    audio = zeros(length(F),2)
    for t in eachindex(F)
        audio[t,1],audio[t,2] = PP.advance_board!(board,F[t],sb.direct_gain)
    end
    loss,dy = stereo_loss(audio,L,R)
    m = board.m
    fill!(m.p,0.)
    fill!(m.u,0.)
    re,im,direct = zero(sb.out_re),zero(sb.out_im),zero(sb.direct_gain)
    indices = findall(<(0.49fs),sb.freq_hz)
    scales = [board.feedback[j]>0 ? sqrt(1+m.θ[j]^2) : 1. for j in eachindex(indices)]
    @inbounds for t in eachindex(F)
        force,l,r = F[t],dy[t,1],dy[t,2]
        direct[1] += l*force
        direct[2] += r*force
        @simd for j in eachindex(indices)
            dw = m.a[j]*m.p[j]+m.b[j]*m.u[j]+board.drive[j]*force
            w = m.p[j]+dw
            du = m.θ[j]*w
            u = m.u[j]+du
            k = indices[j]
            re[1,k] += l*w*scales[j]
            re[2,k] += r*w*scales[j]
            im[1,k] += l*u*scales[j]
            im[2,k] += r*u*scales[j]
            m.p[j] += 2dw
            m.u[j] += 2du
        end
    end
    (;loss,audio,dout_re=re,dout_im=im,ddirect_gain=direct)
end

function backprop_single_note(tr,dy)
    (;key,sb,law,vel,n,fs,soft,checkpoint,history) = tr
    strings = hasproperty(tr,:strings) ? tr.strings : :coupled
    uncoupled = strings === :uncoupled
    size(dy)==(n,2) && all(isfinite,dy) || throw(ArgumentError("invalid stereo adjoint"))
    g = NoteGrad(key,sb)
    vel==0 && return g
    b,board = init(key,sb,law,vel,fs,soft,strings)
    H,m,h = key.hammer,b.m,1/fs
    G,Y,cross = b.Gs,board.Y,b.cross
    D = 1+G*Y
    B = h/(2H.mass_kg)+max(0.,b.compliance-Y/D*cross^2)
    d,db = modalgrad(m),boardadj(board)
    dg,dγ,dgd = zero(b.g),zero(b.γ),zero(b.gdisp)
    dG = dY = dcross = dcomp = dpos = dvel = dstiff = 0.
    cp = min(checkpoint,n)
    tape = History(b,board,cp)
    limit = ceil(Int,0.025fs)
    scalars = Vector{NamedTuple{(:l,:r,:vf,:ff,:v0,:F,:bridge,:v),NTuple{8,Float64}}}(undef,cp)
    @views @inbounds for chunk in reverse(eachindex(history.pos))
        restore!(history,chunk,b,board)
        start = (chunk-1)*cp
        len = min(n-start,cp)
        for i in 1:len
            save!(tape,i,b,board)
            scalars[i] = step!(b,board,sb.direct_gain,h,start+i,limit)
        end
        for i in len:-1:1
            t = start+i
            (;vf,ff,v0,F,bridge,v) = scalars[i]
            p,u = tape.sp[:,i],tape.su[:,i]
            bp,bu = tape.bp[:,i],tape.bu[:,i]
            dbridge = reverse_board!(db,board,g,sb.direct_gain,bp,bu,bridge,dy[t,1],dy[t,2])
            dF = dv = 0.
            @simd for j in eachindex(p)
                ext = b.g[j]*F-b.γ[j]*v
                w = p[j]+(m.a[j]*p[j]+m.b[j]*u[j]+m.c[j]*ext)
                dw = 2m.θ[j]*d.u[j]
                dd = dw+2d.p[j]
                d.θ[j] += 2d.u[j]*w
                d.a[j] += dd*p[j]
                d.b[j] += dd*u[j]
                d.p[j] += dw+dd*m.a[j]
                d.u[j] += dd*m.b[j]
                d.c[j] += dd*ext
                de = dd*m.c[j]
                dg[j] += de*F
                dγ[j] -= de*v
                dF += de*b.g[j]
                dv -= de*b.γ[j]
            end
            dY += dv*bridge
            dbridge += dv*Y
            dnum = dbridge/D
            dD = -dnum*bridge
            dff = dnum
            dvf = dv-G*dnum
            dG -= vf*dnum
            dcross += dnum*F
            dF += dnum*cross
            ddv = dδ = 0.
            if tape.contact[i]
                dhdv = dvel+h/2*dpos
                dF -= h/H.mass_kg*dhdv
                g.dmass_kg += h*F/H.mass_kg^2*dhdv
                dvel += h*dpos
                if F>0
                    vc = yc = 0.
                    @simd for j in eachindex(p)
                        vc += b.g[j]*(p[j]+(m.a[j]*p[j]+m.b[j]*u[j]))
                        yc += b.gdisp[j]*u[j]
                    end
                    rel = tape.vel[i]-(vc-cross*v0)
                    x = tape.pos[i]-yc+h/2*rel-h/2*B*F
                    speed = rel-B*F
                    y = 1+H.felt_alpha*speed
                    elastic = b.stiffness*x^H.felt_p
                    px = elastic*H.felt_p*y/x
                    pv = elastic*H.felt_alpha
                    λ = dF/(1+B*(pv+h/2*px))
                    dstiff += λ*x^H.felt_p*y
                    g.dfelt_p += λ*elastic*y*log(x)
                    g.dfelt_alpha += λ*elastic*speed
                    dδ = λ*px
                    ddv = λ*pv+h/2*dδ
                    dB = -F*ddv
                    g.dmass_kg -= dB*h/(2H.mass_kg^2)
                    if b.compliance>Y/D*cross^2
                        dcomp += dB
                        dcross -= dB*2cross*Y/D
                        dY -= dB*cross^2/D
                        dD += dB*cross^2*Y/D^2
                    end
                    dpos += dδ
                    dvel += ddv
                    dcross += ddv*v0
                    dv0 = ddv*cross/D
                    dvf += dv0
                    dY += dv0*ff
                    dff += dv0*Y
                    dD -= dv0*v0
                end
            end
            dG += Y*dD
            dY += G*dD
            @simd for j in eachindex(p)
                w = p[j]+(m.a[j]*p[j]+m.b[j]*u[j])
                dw = dff*b.γ[j]-ddv*b.g[j]
                dg[j] -= ddv*w
                dγ[j] += dff*w
                dgd[j] -= dδ*u[j]
                d.a[j] += dw*p[j]
                d.b[j] += dw*u[j]
                d.p[j] += dw*(1+m.a[j])
                d.u[j] += dw*m.b[j]-dδ*b.gdisp[j]
            end
            bm = board.m
            @simd for j in 1:board.nc
                db.μ[j] += dvf*(bp[j]+(bm.a[j]*bp[j]+bm.b[j]*bu[j]))
                dw = dvf*board.feedback[j]
                db.m.a[j] += dw*bp[j]
                db.m.b[j] += dw*bu[j]
                db.m.p[j] += dw*(1+bm.a[j])
                db.m.u[j] += dw*bm.b[j]
            end
        end
    end
    uncoupled && (dY = 0.)   # the bridge admittance does not enter the uncoupled strings
    finish_board!(g,db,board,sb,fs,dY)
    g.dy0 = dY
    w = una_corda_weights(key.n_strings,soft)
    total = sum(w)
    for (j,i) in enumerate(b.ind)
        θ,γ,shape,c = m.θ[j],b.γ[j],b.g[j],m.c[j]
        scale = sqrt(1+θ^2)
        d.c[j] += dG*γ^2+dcross*γ*shape+dcomp*shape^2
        dγ[j] += c*(2γ*dG+shape*dcross)
        dg[j] += c*(γ*dcross+2shape*dcomp)+dgd[j]*h/(2θ)
        d.θ[j] += dγ[j]*key.bridge_gamma[i]*θ/scale-dgd[j]*b.gdisp[j]/θ
        g.dbridge_gamma[i] = dγ[j]*scale
        g.dfreq_hz[i],g.dsigma_int[i] = coeff_pullback(θ,key.sigma_int[i],h,d.a[j],d.b[j],d.c[j],d.θ[j])
        s,q,k = Tuple(CartesianIndices(key.freq_hz)[i])
        angle = q==1 ? cos(H.pol_angle) : sin(H.pol_angle)
        da = q==1 ? -sin(H.pol_angle) : cos(H.pol_angle)
        z = k*H.width_ratio
        width = sinc(z)
        dsinc = z==0 ? 0. : (cospi(z)-width)/z
        strike = sinpi(k*H.strike_pos)
        ds = dg[j]*w[s]/(total*sqrt(key.modal_mass_kg))
        g.dstrike_pos += ds*π*k*cospi(k*H.strike_pos)*width*angle
        g.dwidth_ratio += ds*strike*k*dsinc*angle
        g.dpol_angle += ds*strike*width*da
        g.dmodal_mass_kg -= dg[j]*shape/(2key.modal_mass_kg)
    end
    g.dfelt_k = dstiff*b.stiffness/H.felt_k
    g.duc_felt_scale = dstiff*H.felt_k*total/key.n_strings*soft
    weight = (vel/127)^law.gamma
    speedgrad = dvel*hammer_speed(law,vel)
    g.dv_min = speedgrad*(1-weight)/law.v_min
    g.dv_max = speedgrad*weight/law.v_max
    g.dgamma = speedgrad*log(law.v_max/law.v_min)*weight*log(vel/127)
    g
end
function stereo_loss(audio,L,R)
    dy = similar(audio)
    loss = 0.
    for (c,target) in enumerate((L,R))
        loss += stft_loss_grad!(view(dy,:,c),target,view(audio,:,c))
    end
    dy .*= 0.5
    loss/2,dy
end
function note_stft_loss_and_grad(key,sb,law,vel,L,R,fs;kw...)
    result = render_single_note_trace(key,sb,law,vel,L.len,fs;kw...)
    loss,dy = stereo_loss(result.audio,L,R)
    (;loss,grad=backprop_single_note(result.trace,dy),audio=result.audio)
end

# First ten curves describe key geometry. Four more give rate/coupling offsets
# and octave tilts, followed by two families of partial-specific deviations.
const CURVE_BOUNDS = ((0.8,5.2),(1.8,4.2),(0.,0.4),(0.06,0.22),(0.008,0.075),
    (0.02,0.60),(log(4e-5),log(0.25)),(0.25,2.),(0.05,1.5),(0.03,0.60))
const GLOBAL_BOUNDS = ((0.10,0.80),(2.5,7.),(0.40,2.50),(5e-4,1e-2))
sigmoid(x) = exp(-abs(x))/(1+exp(-abs(x)))
fraction(x) = x>=0 ? 1-sigmoid(x) : sigmoid(x)
box(x,(lo,hi)) = clamp(lo+(hi-lo)*fraction(x),lo,hi)
boxgrad(x,(lo,hi)) = (hi-lo)*sigmoid(x)*(1-sigmoid(x))
function unbox(x,(lo,hi))
    s = clamp((x-lo)/(hi-lo),0.002,0.998)
    log(s/(1-s))
end
struct PhysicalCurveParam
    base::PhysicalPianoModel
    knots::Vector{Int}
    n_dev_partials::Int
end
function PhysicalCurveParam(base;knots=[21,28,36,44,52,60,68,76,84,96,108],n_dev_partials=8)
    !isempty(knots) && issorted(knots) && allunique(knots) && n_dev_partials>=0 ||
        throw(ArgumentError("invalid physical curve layout"))
    all(k->all(>(0),k.sigma_damped),base.keys) || throw(ArgumentError("positive damper rates required"))
    PhysicalCurveParam(base,collect(knots),n_dev_partials)
end
# Curve columns per knot: 10 geometry, 4 rate/coupling offsets and tilts, then per-partial
# deviations. An uncoupled base (T-092) has a separate slow-stage (q = 2) decay offset and tilt
# (columns 15, 16) and a third family of deviations, so both stages fit independently.
uncoupled(p) = p.base.strings === :uncoupled
ncolumns(p) = uncoupled(p) ? 16+3p.n_dev_partials : 14+2p.n_dev_partials
function decay_columns(p,q,n)
    nd = p.n_dev_partials
    if uncoupled(p) && q==2
        (offset=15,tilt=16,dev=n<=nd ? 16+2nd+n : 0)
    else
        base = uncoupled(p) ? 16 : 14
        (offset=11,tilt=12,dev=n<=nd ? base+n : 0)
    end
end
coupling_dev_column(p,n) = n<=p.n_dev_partials ? (uncoupled(p) ? 16 : 14)+p.n_dev_partials+n : 0
function layout(p)
    nc = p.base.soundboard.n_coupled
    modes = length(p.base.soundboard.freq_hz)
    nk = length(p.knots)
    stop = 4+nk*ncolumns(p)
    mu = stop+1:stop+nc
    sigma = last(mu)+1:last(mu)+nc
    direct = last(sigma)+1:last(sigma)+2
    re = last(direct)+1:last(direct)+2modes
    im = last(re)+1:last(re)+2modes
    (;curves=5:stop,mu,sigma,direct,re,im)
end
nparams(p) = last(layout(p).im)
function curve_values(k)
    H = k.hammer
    (log10(H.felt_k)-3H.felt_p,H.felt_p,H.felt_alpha,H.strike_pos,H.width_ratio,
     H.pol_angle,log(k.modal_mass_kg),1.,1200log2(k.freq_hz[1,2,1]/k.freq_hz[1,1,1]),
     k.bridge_gamma[1,2,1]/max(k.bridge_gamma[1,1,1],eps()))
end
function pack_physical_param(p)
    x = zeros(nparams(p))
    sb,law = p.base.soundboard,p.base.velocity_law
    x[1:4] .= unbox.((law.v_min,law.v_max,law.gamma,sb.y0),GLOBAL_BOUNDS)
    a = layout(p)
    curves = reshape(view(x,a.curves),length(p.knots),:)
    for (i,knot) in enumerate(p.knots)
        k = p.base.keys[argmin(abs(k.midi-knot) for k in p.base.keys)]
        curves[i,1:10] .= unbox.(curve_values(k),CURVE_BOUNDS)
    end
    for j in 1:sb.n_coupled
        x[a.mu[j]] = unbox(sb.bridge_mu[j],(0.01,2.5))
        x[a.sigma[j]] = unbox(sb.sigma[j],(1.,200.))
    end
    x
end
function weights(knots,k)
    i = clamp(searchsortedlast(knots,k),1,length(knots))
    j = min(i+1,length(knots))
    w = j==i ? 0. : clamp((k-knots[i])/(knots[j]-knots[i]),0.,1.)
    i,j,w
end
# Bound the modulation before exponentiation, including for extreme finite inputs.
modulate(x) = 4tanh(x/4)
modgrad(x) = 1-tanh(x/4)^2
function keycurves(p,curves,k)
    i,j,w = weights(p.knots,k.midi)
    z = (1-w).*curves[i,:] .+ w.*curves[j,:]
    vals = box.(Tuple(z[1:10]),CURVE_BOUNDS)
    (;i,j,w,z,vals)
end
function modeparams(p,k,z,v,s,q,n)
    # Centre the spread in log frequency, preserving the original unison's pitch.
    f0 = exp(sum(log(k.freq_hz[r,1,n]) for r in 1:k.n_strings)/k.n_strings)
    spread = log(k.freq_hz[s,1,n]/f0)
    freq = f0*exp(v[8]*spread+(q-1)*v[9]*log(2)/1200)
    tilt = log2(f0/1000)/4
    cols = decay_columns(p,q,n)
    cdev = coupling_dev_column(p,n)
    a = modulate(z[cols.offset])+tilt*modulate(z[cols.tilt])+(cols.dev>0 ? modulate(z[cols.dev]) : 0.)
    b = modulate(z[13])+tilt*modulate(z[14])+(cdev>0 ? modulate(z[cdev]) : 0.)
    cap = k.sigma_damped[s,q,n]
    prior = unbox(k.sigma_int[s,q,n],(0.,cap))
    sigma = cap*fraction(prior+a)
    coupling = max(1e-8,k.bridge_gamma[s,1,n])*exp(b)*(q==2 ? v[10] : 1.)
    (;freq,sigma,coupling,spread,tilt,dsigma=boxgrad(prior+a,(0.,cap)),cols,cdev)
end
function unpack_key(p,curves,k)
    (;z,vals) = keycurves(p,curves,k)
    force,exponent,alpha,strike,width,angle,logmass = vals
    H = HammerParams(k.hammer.mass_kg,exp10(force+3exponent),exponent,alpha,strike,width,angle,k.hammer.uc_felt_scale)
    f,si,g = ntuple(_->similar(k.freq_hz),3)
    for I in CartesianIndices(f)
        a = modeparams(p,k,z,vals,Tuple(I)...)
        f[I],si[I],g[I] = a.freq,a.sigma,a.coupling
    end
    KeyPhysical(k.midi,k.n_strings,k.has_damper,clamp(exp(logmass),4e-5,0.25),k.n_partials,f,si,k.sigma_damped,g,H)
end

# Signed radiation gains are fitted on local amplitude scales. A bounded map
# also keeps candidates finite when optimisers propose very large steps.
gain_scale(base) = max.(abs.(base),max(1e-4,maximum(abs,base;init=0.)*0.002))
gainmap(base,x) = base .+ gain_scale(base).*reshape(modulate.(x),size(base))
function unpack_physical_model(p,x)
    length(x)==nparams(p) && all(isfinite,x) || throw(ArgumentError("invalid curve parameters"))
    a = layout(p)
    curves = reshape(view(x,a.curves),length(p.knots),:)
    keys = [unpack_key(p,curves,k) for k in p.base.keys]
    b = p.base.soundboard
    lo,hi,gamma,y0 = box.(Tuple(x[1:4]),GLOBAL_BOUNDS)
    mu,sigma = zero(b.bridge_mu),copy(b.sigma)
    for j in 1:b.n_coupled
        mu[j] = box(x[a.mu[j]],(0.01,2.5))
        sigma[j] = box(x[a.sigma[j]],(1.,200.))
    end
    sb = SoundboardModal(y0,b.n_coupled,b.freq_hz,sigma,mu,gainmap(b.out_re,x[a.re]),
        gainmap(b.out_im,x[a.im]),gainmap(b.direct_gain,x[a.direct]))
    PhysicalPianoModel(keys,sb,VelocityLaw(lo,hi,gamma),p.base.half_pedal_start,p.base.half_pedal_end,
        nothing,p.base.strings)
end
function pullback_physical_param(p,x,grads)
    out = zero(x)
    a = layout(p)
    curves = reshape(view(x,a.curves),length(p.knots),:)
    dc = reshape(view(out,a.curves),size(curves))
    sb = p.base.soundboard
    for (midi,g) in grads
        k = p.base.keys[findfirst(k->k.midi==midi,p.base.keys)]
        (;i,j,w,z,vals) = keycurves(p,curves,k)
        dk = g.dfelt_k*exp10(vals[1]+3vals[2])*log(10)
        dv = [dk,g.dfelt_p+3dk,g.dfelt_alpha,g.dstrike_pos,g.dwidth_ratio,
            g.dpol_angle,g.dmodal_mass_kg*exp(vals[7]),0.,0.,0.]
        dz = zero(z)
        for I in CartesianIndices(k.freq_hz)
            s,q,n = Tuple(I)
            m = modeparams(p,k,z,vals,s,q,n)
            df = g.dfreq_hz[I]*m.freq
            dv[8] += df*m.spread
            dv[9] += df*(q-1)*log(2)/1200
            dg = g.dbridge_gamma[I]*m.coupling
            q==2 && (dv[10] += dg/vals[10])
            ds = g.dsigma_int[I]*m.dsigma
            dz[m.cols.offset] += ds
            dz[m.cols.tilt] += ds*m.tilt
            dz[13] += dg
            dz[14] += dg*m.tilt
            m.cols.dev>0 && (dz[m.cols.dev] += ds)
            m.cdev>0 && (dz[m.cdev] += dg)
        end
        dz[11:end] .*= modgrad.(z[11:end])
        dz[1:10] .= dv .* boxgrad.(Tuple(z[1:10]),CURVE_BOUNDS)
        dc[i,:] .+= (1-w).*dz
        dc[j,:] .+= w.*dz
        out[1:4] .+= (g.dv_min,g.dv_max,g.dgamma,g.dy0) .* boxgrad.(Tuple(x[1:4]),GLOBAL_BOUNDS)
        for m in 1:sb.n_coupled
            out[a.mu[m]] += g.dsb_bridge_mu[m]*boxgrad(x[a.mu[m]],(0.01,2.5))
            out[a.sigma[m]] += g.dsb_sigma[m]*boxgrad(x[a.sigma[m]],(1.,200.))
        end
        for (r,base,grad) in ((a.re,sb.out_re,g.dout_re),(a.im,sb.out_im,g.dout_im),
                (a.direct,sb.direct_gain,g.ddirect_gain))
            out[r] .+= vec(grad .* gain_scale(base)) .* modgrad.(x[r])
        end
    end
    out
end
function regularization_loss_and_grad(p,x;w_smooth=1e-4,w_dev=1e-4,w_board=1e-5,w_prior=w_smooth/10)
    a = layout(p)
    g = zero(x)
    c = reshape(view(x,a.curves),length(p.knots),:)
    d = reshape(view(g,a.curves),size(c))
    loss = 0.
    for j in axes(c,2), i in 2:size(c,1)-1
        e = c[i-1,j]-2c[i,j]+c[i+1,j]
        loss += w_smooth*e^2
        de = 2w_smooth*e
        d[i-1,j] += de
        d[i,j] -= 2de
        d[i+1,j] += de
    end
    for j in (uncoupled(p) ? 17 : 15):size(c,2), i in axes(c,1)
        loss += w_dev*c[i,j]^2
        d[i,j] += 2w_dev*c[i,j]
    end
    sb = p.base.soundboard
    for (r,base) in ((a.re,sb.out_re),(a.im,sb.out_im),(a.direct,sb.direct_gain))
        gain = vec(gainmap(base,x[r]))
        loss += w_board*sum(abs2,gain)
        g[r] .+= 2w_board .* gain .* vec(gain_scale(base)) .* modgrad.(x[r])
    end
    for (i,prior) in enumerate((0.25,4.5,1.2,0.002))
        bounds = GLOBAL_BOUNDS[i]
        e = (box(x[i],bounds)-prior)/(bounds[2]-bounds[1])
        loss += w_prior*e^2
        g[i] += 2w_prior*e*boxgrad(x[i],bounds)/(bounds[2]-bounds[1])
    end
    (;loss,grad=g)
end
function refine_single_note(key,sb,law,vels,targets,fs;iters=60,lr=0.03,fit_board=true,
        fft_sizes=(512,2048,8192))
    length(vels)==length(targets)>0 && iters>0 || throw(ArgumentError("empty refinement"))
    law = VelocityLaw(clamp(law.v_min,GLOBAL_BOUNDS[1]...),clamp(law.v_max,GLOBAL_BOUNDS[2]...),
        clamp(law.gamma,GLOBAL_BOUNDS[3]...))
    p = PhysicalCurveParam(PhysicalPianoModel([key],sb,law);knots=[key.midi],n_dev_partials=key.n_partials)
    a = layout(p)
    x = pack_physical_param(p)
    state = Optimisers.setup(Optimisers.Adam(lr),x)
    objectives = [ntuple(c->STFTLoss(t[:,c];nffts=fft_sizes),2) for t in targets]
    losses = Float64[]
    best = Inf
    bestmodel = p.base
    for step in 1:iters+1
        m = unpack_physical_model(p,x)
        grads = Tuple{Int,NoteGrad}[]
        loss = 0.
        for (v,(L,R)) in zip(vels,objectives)
            r = note_stft_loss_and_grad(only(m.keys),m.soundboard,law,v,L,R,fs)
            push!(grads,(key.midi,r.grad))
            loss += r.loss/length(vels)
        end
        if loss<best
            best,bestmodel = loss,m
        end
        push!(losses,loss)
        step>iters && break
        d = pullback_physical_param(p,x,grads)./length(vels)
        d[1:4] .= 0
        d[a.curves[8:10]] .= 0
        d[first(a.mu):last(a.sigma)] .= 0
        fit_board || (d[first(a.direct):end] .= 0)
        Optimisers.adjust!(state,lr*(0.05+0.95*(1+cospi((step-1)/iters))/2))
        state,x = Optimisers.update!(state,x,d)
    end
    (;key=only(bestmodel.keys),sb=bestmodel.soundboard,law,losses)
end
end # module
