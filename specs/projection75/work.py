"""Measure pricing alone at fixed update counts from two source revisions."""

from pathlib import Path
import subprocess
import tempfile

FILE = "src/search/mip/construction/penalty.rs"


def isolate(source):
    # Build only the cover reader and pricing kernels. Replace the
    # time stop with a fixed count, leaving epochs and steps untouched.
    header = source[source.index("struct Limit") : source.index("// A deletion")]
    reader = source[
        source.index("impl Cover {") : source.index("    // On a fixed-cardinality")
    ]
    start = min(
        source.find("    fn " + f)
        for f in ("advance(", "reduced(")
        if "    fn " + f in source
    )
    kernel = source[start : source.index("    fn toggle(")]
    kernel = kernel.replace("end: Instant", "limit: u64").replace(
        "Instant::now() >= end", "t > limit"
    )
    assert "t > limit" in kernel
    # Public wrapper evaluates the same raw box bound and can also
    # return the trivial bound (zero on this model).
    kernel = kernel.replace("safe_dual_bound_raw", "safe_dual_bound")
    return header + reader + kernel + "}"


def main():
    helper = Path("src/search/mip/construction.rs").read_text()
    common = "use edgesolver::lp::LinearProgram;\n"
    common += helper[helper.index("fn valid(") : helper.index("fn positive(")]
    common += helper[helper.index("fn row(") : helper.index("fn incident(")]
    runner = """
fn main(){
    let lp=edgesolver::mps::parse(&std::fs::read_to_string("tmp/71/trento1.mps").unwrap()).unwrap().lp;
    let model=Cover::read(&lp).unwrap();
    for limit in [1024,4096,16384]{
        let (bound,_,iters)=model.price(&lp,limit);
        assert_eq!(iters,limit);
        println!("{iters},{bound}");
    }
}
"""
    parent = subprocess.check_output(["git", "show", "44ae10b:" + FILE], text=True)
    print("build,iterations,dual")
    with tempfile.TemporaryDirectory() as temp:
        src = Path(temp) / "kernel.rs"
        binary = src.with_suffix("")
        for label, body in [("base", parent), ("edge", Path(FILE).read_text())]:
            src.write_text(common + isolate(body) + runner)
            subprocess.run(
                [
                    "rustc",
                    "-O",
                    "--edition=2024",
                    "-L",
                    "dependency=target/release/deps",
                    "--extern",
                    "edgesolver=target/release/libedgesolver.rlib",
                    str(src),
                    "-o",
                    str(binary),
                ],
                check=True,
            )
            for result in subprocess.check_output([binary], text=True).splitlines():
                print(label + "," + result)


if __name__ == "__main__":
    main()
