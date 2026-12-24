# Where the example data comes from

Small files for the examples and tests, with their sources.

* [iris.csv](iris.csv) contains 150 rows and four numeric columns in original order, measured in cm. Source [Fisher, R. (1936), Iris, UCI Machine Learning Repository](https://doi.org/10.24432/C56C76), [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). From the [archive](https://archive.ics.uci.edu/static/public/53/iris.zip) use `bezdekIris.data`, drop the class label and blank line, retain every measurement. Rows 35 and 38 follow the corrected values in the [dataset notes](https://archive.ics.uci.edu/dataset/53/iris). The archive also contains a different `iris.data`. No training, species labels or scaling are involved.
* [packing.txt](packing.txt) and [graph.txt](graph.txt) are original test fixtures. The former contains item count, mass vector, benefit vector and capacity. The latter is a path graph for the positions in [median.hxm](../examples/median.hxm).
* [OR-Library](https://people.brunel.ac.uk/~mastjjb/jeb/orlib/pmedinfo.html), J. E. Beasley, *A note on solving large p-median problems*, EJOR 21 (1985), 270–273, Table 2. [bench.sh](../scripts/bench.sh) downloads pmed1 through pmed5 into the ignored tmp directory on demand. They are external research instances, excluded from the package. These five graphs each have 100 vertices and 200 input edges. Reference costs come from [pmedopt](https://people.brunel.ac.uk/~mastjjb/jeb/orlib/files/pmedopt.txt).
* [SHA-256 manifest](checksums.txt) covers the original graph bytes and the derived CSV, relative to the project root. Run `shasum -a 256 -c data/checksums.txt` after fetching instances.

Prepare a whitespace-delimited file for the [continuous HXM model](../examples/iris.hxm) with `tr ',' ' ' < data/iris.csv > iris.txt`. For the [facility model](../examples/facilities.hxm), the benchmark checker converts the graph into n, p and a row-major shortest-path matrix. These are different input contracts. Do not supply a raw edge list to the matrix model.

The original [line.matrix](line.matrix) fixture is the dense version of graph.txt. Run `target/release/kortral examples/facilities.hxm inFileName=data/line.matrix` to obtain objective 5.
