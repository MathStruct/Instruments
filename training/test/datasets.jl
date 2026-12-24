# Tests of InstrumentsTraining.Datasets (T-014), offline: hand-built zips (plain and zip64),
# a local tar.xz and a fake downloader stand in for the official servers.
using InstrumentsTraining.Datasets
using CodecXz: XzCompressorStream
using CodecZlib: transcode, DeflateCompressor
using SHA: sha256
using Tar: Tar
using TOML: TOML

u16(x) = reinterpret(UInt8, [htol(UInt16(x))])
u32(x) = reinterpret(UInt8, [htol(UInt32(x))])
u64(x) = reinterpret(UInt8, [htol(UInt64(x))])

"""
A zip of `members` (name => bytes), deflated or stored. With `zip64 = true` every size and
offset goes through the zip64 extra field and the zip64 end records (valid for small files
too), as in MAESTRO's 108 GB zip.
"""
function make_zip(members; zip64 = false, deflate = true)
    io = IOBuffer()
    cd = IOBuffer()
    for (name, data) in members
        comp = deflate ? transcode(DeflateCompressor, data) : data
        crc = Datasets.crc32_file(write_tmp(data))
        off = position(io)
        n = Vector{UInt8}(name)
        local_extra = zip64 ? [u16(1); u16(16); u64(length(data)); u64(length(comp))] : UInt8[]
        write(io, b"PK\x03\x04", u16(45), u16(0), u16(deflate ? 8 : 0), u16(0), u16(0), u32(crc),
            u32(zip64 ? 0xffffffff : length(comp)), u32(zip64 ? 0xffffffff : length(data)),
            u16(length(n)), u16(length(local_extra)), n, local_extra, comp)
        # central record: a foreign extra field first, then zip64 (usize, csize, offset)
        ut = [u16(0x5455); u16(5); UInt8[1, 0, 0, 0, 0]]
        z = zip64 ? [u16(1); u16(24); u64(length(data)); u64(length(comp)); u64(off)] : UInt8[]
        extra = [ut; z]
        write(cd, b"PK\x01\x02", u16(45), u16(45), u16(0), u16(deflate ? 8 : 0), u16(0), u16(0),
            u32(crc), u32(zip64 ? 0xffffffff : length(comp)),
            u32(zip64 ? 0xffffffff : length(data)), u16(length(n)), u16(length(extra)), u16(0),
            u16(0), u16(0), u32(0), u32(zip64 ? 0xffffffff : off), n, extra)
    end
    cd_off = position(io)
    cdb = take!(cd)
    write(io, cdb)
    k = length(members)
    if zip64
        rec_off = position(io)
        write(io, b"PK\x06\x06", u64(44), u16(45), u16(45), u32(0), u32(0), u64(k), u64(k),
            u64(length(cdb)), u64(cd_off))
        write(io, b"PK\x06\x07", u32(0), u64(rec_off), u32(1))
        write(io, b"PK\x05\x06", u16(0), u16(0), u16(0xffff), u16(0xffff), u32(0xffffffff),
            u32(0xffffffff), u16(0))
    else
        write(io, b"PK\x05\x06", u16(0), u16(0), u16(k), u16(k), u32(length(cdb)), u32(cd_off),
            u16(0))
    end
    return take!(io)
end

write_tmp(data) = (p = tempname(); write(p, data); p)
hex(data) = bytes2hex(sha256(data))

@testset "Datasets" begin
    @testset "data-sources.toml is valid and complete" begin
        srcs = load_sources(joinpath(@__DIR__, "..", "data-sources.toml"))
        @test Set(keys(srcs)) == Set(["salamander", "maps", "maestro", "jrhodes3d", "sullivan_ep200", "sullivan_cp80"])
        @test srcs["salamander"]["license"] == "CC-BY-3.0"
        @test srcs["maps"]["method"] == "manual"
        # E-003: pinned to a commit and complete, so the licence read is the licence fetched
        for (id, lic, n, rev) in (
            ("jrhodes3d", "CC-BY-4.0", 69,
             "sfzinstruments/jlearman.jRhodes3d/4508215a0ec6613a2af19d6f4dc7b329e0e7bba0/"),
            ("sullivan_ep200", "CC-BY-3.0", 45,
             "sfzinstruments/GregSullivan.E-Pianos/8c3e581acda3594b553948ff0222d4f84a698376/"),
            ("sullivan_cp80", "CC-BY-3.0", 84,
             "sfzinstruments/GregSullivan.E-Pianos/8c3e581acda3594b553948ff0222d4f84a698376/"))
            ds = srcs[id]
            @test ds["license"] == lic
            @test length(unique(f["path"] for f in ds["files"])) == length(ds["files"]) == n
            @test any(f -> f["path"] == "LICENSE", ds["files"])
            @test all(f -> startswith(f["url"], "https://raw.githubusercontent.com/" * rev), ds["files"])
            @test all(f -> occursin(r"^[0-9a-f]{64}$", f["sha256"]), ds["files"])
            @test sum(f -> f["size"], ds["files"]) == ds["total_size"]
        end
        @test length(srcs["maestro"]["members"]) == 50          # T-014: 10, T-048 D3: five per year
        # the recorded archive must carry a checksum: that is the point of the task
        f = only(srcs["salamander"]["files"])
        @test occursin(r"^[0-9a-f]{64}$", f["sha256"]) && f["size"] == srcs["salamander"]["total_size"]
        for (id, ds) in srcs, f in get(ds, "files", [])
            ds["method"] == "manual" && continue
            @test startswith(f["url"], "https://")
        end
        # MAPS is recorded completely: the four Disklavier archives carry checksums
        maps = srcs["maps"]
        @test length(maps["files"]) == 4
        @test all(f -> occursin(r"^[0-9a-f]{64}$", get(f, "sha256", "")), maps["files"])
        @test sum(f -> f["size"], maps["files"]) == maps["total_size"]
        # MAESTRO is recorded completely: every file and every member has a checksum
        mae = srcs["maestro"]
        @test all(f -> occursin(r"^[0-9a-f]{64}$", get(f, "sha256", "")), [mae["files"]; mae["members"]])
        @test sum(f -> f["size"], [mae["files"]; mae["members"]]) == mae["total_size"]
    end

    @testset "load_sources rejects bad entries" begin
        good = """
        [x]
        name = "X"\nlicense = "CC0-1.0"\nlicense_url = "u"\nattribution = "a"\nhomepage = "h"
        method = "download"
        """
        mktempdir() do d
            p = joinpath(d, "s.toml")
            write(p, good * "[[x.files]]\nurl = \"https://e/a\"\npath = \"a\"\n")
            @test haskey(load_sources(p), "x")
            for bad in ("[[x.files]]\nurl = \"https://e/a\"\npath = \"../a\"\n",
                        "[[x.files]]\npath = \"a\"\n",                       # no url
                        "[[x.files]]\nurl = \"u\"\npath = \"a\"\nsha256 = \"abc\"\nsize = 1\n",
                        "[[x.files]]\nurl = \"u\"\npath = \"a\"\nsha256 = \"$(hex(UInt8[]))\"\n",
                        "[[x.files]]\nurl = \"u\"\npath = \"a\"\nextract = \"zip\"\n")
                write(p, good * bad)
                @test_throws ErrorException load_sources(p)
            end
            write(p, replace(good, "method = \"download\"" => "method = \"torrent\""))
            @test_throws ErrorException load_sources(p)
            write(p, replace(good, "homepage = \"h\"\n" => ""))
            @test_throws ErrorException load_sources(p)
        end
    end

    @testset "sha256 and crc32 of files" begin
        p = write_tmp(b"The quick brown fox jumps over the lazy dog")
        @test sha256_file(p) == "d7a8fbb307d7809469ca9abcb0082e4f8d5651e46d3cdb762d02d0bf37c9e592"
        @test crc32_file(p) == 0x414fa339
    end

    @testset "zip central directory and extraction ($(zip64 ? "zip64" : "plain"), $(deflate ? "deflate" : "stored"))" for zip64 in (false, true), deflate in (true, false)
        a = rand(UInt8, 300_000)
        b = Vector{UInt8}(repeat("piano ", 10_000))
        z = make_zip(["top/a.wav" => a, "top/sub/b.txt" => b, "top/empty" => UInt8[]];
            zip64, deflate)
        path = write_tmp(z)
        reads = Ref(0)
        rr0 = file_range_reader(path)
        rr = (x, y) -> (reads[] += 1; rr0(x, y))
        es = zip_entries(rr, length(z))
        @test reads[] <= 3                         # tail (+ zip64 record) + directory
        @test [e.name for e in es] == ["top/a.wav", "top/sub/b.txt", "top/empty"]
        @test es[1].usize == length(a) && es[2].usize == length(b)
        mktempdir() do d
            for (e, data) in zip(es, (a, b, UInt8[]))
                dest = joinpath(d, e.name)
                extract_zip_entry(rr, e, dest; chunk = 4096)   # many range reads per member
                @test read(dest) == data
                @test !isfile(dest * ".part")
            end
            # a corrupted CRC is caught and leaves no output
            e = es[2]
            bad = ZipEntry(e.name, e.method, ~e.crc32, e.csize, e.usize, e.offset)
            @test_throws ErrorException extract_zip_entry(rr, bad, joinpath(d, "x"))
            @test !isfile(joinpath(d, "x"))
        end
    end

    @testset "fetch_dataset: download, verify, extract, resume, reject" begin
        mktempdir() do d
            # a tar.xz "release" on a fake server
            src = joinpath(d, "release")
            mkpath(joinpath(src, "Piano", "48khz24bit"))
            write(joinpath(src, "Piano", "48khz24bit", "C4v8.wav"), rand(UInt8, 1000))
            write(joinpath(src, "Piano", "README"), "readme")
            archive = joinpath(d, "release.tar.xz")
            open(archive, "w") do io
                s = XzCompressorStream(io)
                Tar.create(src, s)
                close(s)
            end
            bytes = read(archive)
            calls = String[]
            fake_download(url, dest; size = nothing) = begin
                push!(calls, url)
                mkpath(dirname(dest))
                part = dest * ".part"
                have = isfile(part) ? filesize(part) : 0
                open(io -> write(io, bytes[have+1:end]), part, have > 0 ? "a" : "w")
                mv(part, dest; force = true)
            end
            ds = Dict{String,Any}("name" => "T", "method" => "download", "files" => [Dict{String,Any}(
                "url" => "https://example.org/release.tar.xz", "path" => "release.tar.xz",
                "size" => length(bytes), "sha256" => hex(bytes),
                "extract" => "tar.xz", "extract_to" => "samples")])
            dir = joinpath(d, "data", "t")
            rep = fetch_dataset(ds, dir; download = fake_download)
            @test rep == ["release.tar.xz" => :ok]
            @test read(joinpath(dir, "samples", "Piano", "README"), String) == "readme"
            # second run: nothing downloaded again
            fetch_dataset(ds, dir; download = fake_download)
            @test length(calls) == 1
            # an interrupted download (.part present) resumes from where it stopped
            rm(joinpath(dir, "release.tar.xz"))
            write(joinpath(dir, "release.tar.xz.part"), bytes[1:100])
            fetch_dataset(ds, dir; download = fake_download)
            @test read(joinpath(dir, "release.tar.xz")) == bytes
            # a corrupted file on disk is set aside as .bad and fetched again
            write(joinpath(dir, "release.tar.xz"), reverse(bytes))
            fetch_dataset(ds, dir; download = fake_download)
            @test isfile(joinpath(dir, "release.tar.xz.bad"))
            @test verify_dataset(ds, dir) == ["release.tar.xz" => :ok]
            # a server that serves something else fails loudly
            ds2 = deepcopy(ds)
            ds2["files"][1]["sha256"] = hex(UInt8[1])
            rm(joinpath(dir, "release.tar.xz"))
            @test_throws ErrorException fetch_dataset(ds2, dir; download = fake_download)
        end
    end

    @testset "fetch_dataset: zip subset by range requests, then record" begin
        wav1, wav2, other = rand(UInt8, 50_000), rand(UInt8, 70_000), rand(UInt8, 10)
        z = make_zip(["ds-v1/2004/a.wav" => wav1, "ds-v1/2018/b.wav" => wav2,
                      "ds-v1/2018/c.wav" => other]; zip64 = true)
        zpath = write_tmp(z)
        midi = b"MThd"
        ds = Dict{String,Any}("name" => "Z", "method" => "zip-subset", "zip_url" => "https://e/z.zip",
            "zip_size" => length(z), "zip_prefix" => "ds-v1/",
            "files" => [Dict{String,Any}("url" => "https://e/m", "path" => "midi.zip")],
            "members" => [Dict{String,Any}("path" => "2004/a.wav"),
                          Dict{String,Any}("path" => "2018/b.wav")])
        dl(url, dest; size = nothing) = (mkpath(dirname(dest)); write(dest, midi))
        mktempdir() do dir
            rep = fetch_dataset(ds, dir; read_range = file_range_reader(zpath), download = dl)
            @test all(s -> s == :unrecorded, last.(rep))
            @test read(joinpath(dir, "2004", "a.wav")) == wav1
            @test read(joinpath(dir, "2018", "b.wav")) == wav2
            @test !isfile(joinpath(dir, "2018", "c.wav"))      # only the subset
            # record → paste into the sources → verify is :ok
            out = sprint(io -> record_dataset(io, "z", ds, dir))
            rec = TOML.parse(out)["z"]
            @test [m["sha256"] for m in rec["members"]] == [hex(wav1), hex(wav2)]
            @test rec["files"][1]["sha256"] == hex(midi) && rec["files"][1]["url"] == "https://e/m"
            ds["members"], ds["files"] = rec["members"], rec["files"]
            @test all(s -> s == :ok, last.(verify_dataset(ds, dir)))
            # once recorded, nothing is fetched again (the reader would fail)
            boom = (a, b) -> error("no network")
            @test all(s -> s == :ok, last.(fetch_dataset(ds, dir; read_range = boom, download = dl)))
            # a member that is not in the zip is an error
            ds["members"] = [Dict{String,Any}("path" => "2004/missing.wav")]
            @test_throws ErrorException fetch_dataset(ds, dir; read_range = file_range_reader(zpath),
                download = dl)
        end
    end

    @testset "manual dataset: verify only, record what was placed" begin
        ds = Dict{String,Any}("name" => "M", "method" => "manual")
        mktempdir() do dir
            mkpath(joinpath(dir, "ISOL", "NO"))
            write(joinpath(dir, "ISOL", "NO", "n60.wav"), b"x")
            write(joinpath(dir, "ISOL", "NO", "n60.txt"), b"y")
            write(joinpath(dir, "junk.part"), b"z")
            @test fetch_dataset(ds, dir) == []         # nothing listed, nothing downloaded
            rec = TOML.parse(sprint(io -> record_dataset(io, "m", ds, dir)))["m"]["files"]
            @test [f["path"] for f in rec] == [joinpath("ISOL", "NO", "n60.txt"),
                                               joinpath("ISOL", "NO", "n60.wav")]
            ds["files"] = rec
            @test all(s -> s == :ok, last.(verify_dataset(ds, dir)))
            write(joinpath(dir, "ISOL", "NO", "n60.wav"), b"w")    # same size, other bytes
            @test verify_dataset(ds, dir)[2] == (joinpath("ISOL", "NO", "n60.wav") => :mismatch)
        end
    end
end
