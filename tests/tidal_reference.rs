#[test]
#[ignore = "requires explicitly supplied, locally downloaded reference sources"]
fn reference_engine_runs_under_worker_limits_without_browser_or_node() {
    let path = std::env::var("RIBBER_TIDAL_REFERENCE").expect("Set RIBBER_TIDAL_REFERENCE");
    let probe = std::env::var("RIBBER_TIDAL_PROBE").expect("Set RIBBER_TIDAL_PROBE");
    let mut source = std::fs::read_to_string(path).unwrap();
    if std::env::var_os("RIBBER_TIDAL_FIX_LEGACY").is_some() {
        source = source.replace("/^[\\[\\d\\d?m/g", "/\\x1b\\[\\d\\d?m/g");
    }
    let mut context = boa_engine::Context::default();
    context
        .runtime_limits_mut()
        .set_loop_iteration_limit(10_000);
    context.runtime_limits_mut().set_recursion_limit(128);
    context
        .eval(boa_engine::Source::from_bytes(
            "var console={log(){},warn(){},error(){},info(){},debug(){}};",
        ))
        .unwrap_or_else(|error| panic!("{error}"));
    if std::env::var_os("RIBBER_TIDAL_FIX_LEGACY").is_some() {
        context.eval(boa_engine::Source::from_bytes(
            "String.prototype.substr=function(start,length){start=start<0?Math.max(this.length+start,0):start;return this.slice(start,length===undefined?undefined:start+length)};",
        )).unwrap_or_else(|error|panic!("{error}"));
    }
    context
        .eval(boa_engine::Source::from_bytes(&source))
        .unwrap_or_else(|error| panic!("{error}"));
    let result = context
        .eval(boa_engine::Source::from_bytes(&probe))
        .unwrap_or_else(|error| panic!("{error}"));
    let actual = result
        .to_string(&mut context)
        .unwrap()
        .to_std_string_escaped();
    if let Ok(expected) = std::env::var("RIBBER_TIDAL_EXPECT") {
        assert_eq!(actual, expected);
    }
    println!("{actual}");
}
