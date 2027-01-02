#!/usr/bin/env python3
"""Diagnostic-only symmetric source overlay; never applied to production source."""
import hashlib, pathlib, sys
root = pathlib.Path(sys.argv[1])
native = root / "crates/cbvault/src/query/native.rs"
cli = root / "crates/cbvault-cli/src/search.rs"


def once(s, old, new):
    assert s.count(old) == 1, old
    return s.replace(old, new)


s = native.read_text()
start = s.index("    pub fn search_manoeuvre(")
end = s.index("\n    }", start) + len("\n    }")
body = s[start:end]
# Both precise old functions were independently proven byte-identical.
assert hashlib.sha256(body.encode()).hexdigest() == "a72878b957abc1f6d829893e7144917b14269421526a80f191d57a95bd78c164"
body = once(body, "        let mut lo = first;", """        let mut header_ns = 0u128;
        let mut replay_ns = 0u128;
        let mut wave_count = 0u32;
        let mut lo = first;""")
body = once(body, "            let (candidates, d) = self.search_range_u32(query, context, lo, hi, None, cancel)?;", """            let phase_start = std::time::Instant::now();
            let (candidates, d) = self.search_range_u32(query, context, lo, hi, None, cancel)?;
            header_ns += phase_start.elapsed().as_nanos();
            wave_count += 1;""")
body = once(body, "            let found = context.collect_query_ranges(&parts, |&(lo, hi)| {", """            let phase_start = std::time::Instant::now();
            let found = context.collect_query_ranges(&parts, |&(lo, hi)| {""")
body = once(body, "            })?;\n            cancel.check()?;", """            })?;
            replay_ns += phase_start.elapsed().as_nanos();
            cancel.check()?;""")
body = once(body, "        Ok((ids, total))", """        eprintln!("CBVPHASE_NATIVE {} {} {}", header_ns, replay_ns, wave_count);
        Ok((ids, total))""")
native.write_text(s[:start] + body + s[end:])

s = cli.read_text()
s = once(s, "    let db = Database::open_with_mode(db_path.ok_or(USAGE)?, read_mode)?;", """    let phase_open = Instant::now();
    let db = Database::open_with_mode(db_path.ok_or(USAGE)?, read_mode)?;
    let open_ns = phase_open.elapsed().as_nanos();""")
s = once(s, "    let query = query.compile(material_page)?;", """    let query = query.compile(material_page)?;
    let compile_ns = t0.elapsed().as_nanos();
    let phase_session = Instant::now();""")
s = once(s, "    let cancel = q::Cancellation::default();", """    let cancel = q::Cancellation::default();
    let session_ns = phase_session.elapsed().as_nanos();
    let phase_search = Instant::now();""")
s = once(s, "    let count = diagnostics.matches;", """    let search_ns = phase_search.elapsed().as_nanos();
    let count = diagnostics.matches;""")
s = once(s, "    let seconds = t0.elapsed().as_secs_f64();", """    let seconds = t0.elapsed().as_secs_f64();
    eprintln!("CBVPHASE_CLI {} {} {} {}", open_ns, compile_ns, session_ns, search_ns);""")
cli.write_text(s)
