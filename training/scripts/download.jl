# Fetch and verify the datasets of training/data-sources.toml into data/<id>/ (ADR-0007).
#
#   julia --project=training training/scripts/download.jl list
#   julia --project=training training/scripts/download.jl <id>          # download + verify
#   julia --project=training training/scripts/download.jl verify <id>   # verify only
#   julia --project=training training/scripts/download.jl record <id>   # print checksums
#
# <id> is salamander, maps, maestro, jrhodes3d, sullivan_ep200 or sullivan_cp80. `--data DIR` overrides the data root (default:
# data/ next to training/). Manual datasets (maps) are verified, never downloaded.

using InstrumentsTraining.Datasets
using Printf: @printf, @sprintf

const ROOT = dirname(dirname(@__DIR__))
const SOURCES = joinpath(ROOT, "training", "data-sources.toml")

function main(args)
    data = joinpath(ROOT, "data")
    if (i = findfirst(==("--data"), args)) !== nothing
        data = abspath(args[i+1])
        args = [args[1:i-1]; args[i+2:end]]
    end
    srcs = load_sources(SOURCES)
    usage() = (println(stderr, "usage: download.jl [list | <id> | verify <id> | record <id>] [--data DIR]");
               exit(2))
    isempty(args) && usage()
    if args[1] == "list"
        for (id, ds) in sort!(collect(srcs); by = first)
            sz = get(ds, "total_size", nothing)
            @printf("%-11s %-10s %-20s %s\n", id, ds["method"], ds["license"],
                sz === nothing ? "" : @sprintf("%.2f GB", sz / 1e9))
        end
        return
    end
    cmd, id = length(args) == 1 ? ("fetch", args[1]) : (args[1], args[2])
    haskey(srcs, id) || (println(stderr, "unknown dataset `$id`; try `list`"); exit(2))
    ds, dir = srcs[id], joinpath(data, id)
    if cmd == "record"
        record_dataset(stdout, id, ds, dir)
        return
    elseif cmd == "fetch" && ds["method"] != "manual"
        report = fetch_dataset(ds, dir)
    elseif cmd in ("fetch", "verify")
        report = verify_dataset(ds, dir)
    else
        usage()
    end
    println(ds["name"], " — ", ds["license"], " — ", ds["attribution"])
    for (p, s) in report
        println(rpad(string(s), 11), p)
    end
    if isempty(report)
        println("nothing recorded yet for $id: place the files under $dir, run `record $id`, ",
            "and commit the output into training/data-sources.toml")
        exit(1)
    end
    all(s -> s == :ok, last.(report)) || exit(1)
end

main(ARGS)
