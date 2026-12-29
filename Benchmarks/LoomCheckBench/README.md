# Check benchmark

Instructions `loomc` takes over the largest documents of this repository that compile with the standard libraries: `compile` is the ordinary compile without warnings, `check` is the same compile with the checks of `loomc check`. Each document is a process of its own and the counts are summed. Needs Linux, cargo and valgrind.

```sh
Benchmarks/LoomCheckBench/run.sh
```

To compare a change, run it in the change and in a second worktree of its base.
