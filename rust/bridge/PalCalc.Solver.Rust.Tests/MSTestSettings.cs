// Tests run in parallel on purpose: it also checks that several threads can call
// the Rust library at once, which the solver will do.
[assembly: Parallelize(Scope = ExecutionScope.MethodLevel)]
