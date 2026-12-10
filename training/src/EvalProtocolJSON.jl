# The pack format is plain RFC 8259 JSON. Sort object keys for reproducible packs.

function json_string(io, s)
    isvalid(s) || throw(ArgumentError("invalid UTF-8 string"))
    print(io, '"')
    for c in s
        if c == '"' || c == '\\'
            print(io, '\\', c)
        elseif c < ' '
            @printf(io, "\\u%04x", UInt32(c))
        else
            print(io, c)
        end
    end
    print(io, '"')
end

function json_write(io, x)
    if x === nothing
        print(io, "null")
    elseif x isa Bool || x isa Integer
        print(io, x)
    elseif x isa AbstractFloat && isfinite(x)
        print(io, string(x isa Union{Float16,Float32} ? Float64(x) : x))
    elseif x isa AbstractString
        json_string(io, x)
    elseif x isa NamedTuple
        json_write(io, Dict(string(k) => v for (k,v) in pairs(x)))
    elseif x isa AbstractDict
        all(k -> k isa AbstractString, keys(x)) || throw(ArgumentError("JSON keys must be strings"))
        print(io, '{')
        for (i, k) in enumerate(sort!(collect(keys(x))))
            i == 1 || print(io, ',')
            json_string(io, k)
            print(io, ':')
            json_write(io, x[k])
        end
        print(io, '}')
    elseif x isa Union{AbstractVector,Tuple}
        print(io, '[')
        for (i, item) in enumerate(x)
            i == 1 || print(io, ',')
            json_write(io, item)
        end
        print(io, ']')
    else
        throw(ArgumentError("unsupported JSON value of type $(typeof(x))"))
    end
end

json_encode(x) = sprint(json_write, x)

mutable struct JSONCursor
    data::Vector{UInt8}
    pos::Int
end

peek(c::JSONCursor) = c.pos <= length(c.data) ? c.data[c.pos] : 0x00
bad_json(c::JSONCursor) = throw(ArgumentError("invalid JSON at byte $(c.pos)"))

function take_byte(c::JSONCursor)
    c.pos <= length(c.data) || bad_json(c)
    b = c.data[c.pos]
    c.pos += 1
    return b
end

function whitespace(c::JSONCursor)
    while peek(c) in (0x20, 0x09, 0x0d, 0x0a)
        c.pos += 1
    end
end

function consume(c::JSONCursor, ch)
    peek(c) == UInt8(ch) || return false
    c.pos += 1
    return true
end

function hex4(c::JSONCursor)
    bytes = [take_byte(c) for _ in 1:4]
    all(isxdigit, Char.(bytes)) || bad_json(c)
    return parse(UInt32, String(bytes); base = 16)
end

function parse_string(c::JSONCursor)
    consume(c, '"') || bad_json(c)
    io = IOBuffer()
    while true
        b = take_byte(c)
        b < 0x20 && bad_json(c)
        b == UInt8('"') && break
        if b != UInt8('\\')
            write(io, b)
            continue
        end
        escape = Char(take_byte(c))
        if escape in ('"', '\\', '/')
            print(io, escape)
        elseif escape == 'u'
            cp = hex4(c)
            if 0xd800 <= cp <= 0xdbff
                consume(c, '\\') && consume(c, 'u') || bad_json(c)
                trail = hex4(c)
                0xdc00 <= trail <= 0xdfff || bad_json(c)
                cp = 0x10000 + ((cp - 0xd800) << 10) + trail - 0xdc00
            elseif 0xdc00 <= cp <= 0xdfff
                bad_json(c)
            end
            print(io, Char(cp))
        else
            i = findfirst(==(escape), "bfnrt")
            i === nothing && bad_json(c)
            print(io, "\b\f\n\r\t"[i])
        end
    end
    s = String(take!(io))
    isvalid(s) || bad_json(c)
    return s
end

digit(b) = UInt8('0') <= b <= UInt8('9')
function digits(c::JSONCursor)
    digit(peek(c)) || bad_json(c)
    while digit(peek(c))
        c.pos += 1
    end
end

function parse_number(c::JSONCursor)
    start = c.pos
    consume(c, '-')
    consume(c, '0') || digits(c)
    decimal = consume(c, '.')
    decimal && digits(c)
    exponent = consume(c, 'e') || consume(c, 'E')
    if exponent
        consume(c, '+') || consume(c, '-')
        digits(c)
    end
    s = String(c.data[start:c.pos-1])
    if decimal || exponent
        n = tryparse(Float64, s)
        n !== nothing && isfinite(n) && return n
        return parse(BigFloat, s)
    end
    n = tryparse(Int, s)
    return n === nothing ? parse(BigInt, s) : n
end

function parse_json_value(c::JSONCursor, depth)
    depth <= 256 || bad_json(c)
    whitespace(c)
    b = Char(peek(c))
    if b == '"'
        return parse_string(c)
    elseif consume(c, '{')
        out = Dict{String,Any}()
        whitespace(c)
        consume(c, '}') && return out
        while true
            whitespace(c)
            key = parse_string(c)
            whitespace(c)
            consume(c, ':') || bad_json(c)
            out[key] = parse_json_value(c, depth + 1)
            whitespace(c)
            consume(c, '}') && return out
            consume(c, ',') || bad_json(c)
        end
    elseif consume(c, '[')
        out = Any[]
        whitespace(c)
        consume(c, ']') && return out
        while true
            push!(out, parse_json_value(c, depth + 1))
            whitespace(c)
            consume(c, ']') && return out
            consume(c, ',') || bad_json(c)
        end
    elseif b == '-' || digit(peek(c))
        return parse_number(c)
    end
    for (word, value) in (("true", true), ("false", false), ("null", nothing))
        b == first(word) || continue
        for ch in codeunits(word)
            take_byte(c) == ch || bad_json(c)
        end
        return value
    end
    return bad_json(c)
end

function json_parse(s::AbstractString)
    c = JSONCursor(collect(codeunits(String(s))), 1)
    result = parse_json_value(c, 0)
    whitespace(c)
    c.pos == length(c.data) + 1 || bad_json(c)
    return result
end
