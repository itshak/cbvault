"""Change exactly one established implementation on disposable CI checkouts."""
import pathlib,sys
root=pathlib.Path(sys.argv[1])
arm=sys.argv[2]
if arm=="walk":
    p=root/"crates/cbvault/src/bridge/walk.rs"
    s=p.read_text()
    start=s.index("/// A full validated native walk with no board-cache demand")
    end=s.index("/// Every buffer one walk needs",start)
    s=s[:start]+s[end:]
    for name in ("walk_from","cbvault_chess::v2::walk_v2_from"):
        marker="        if matches!(start, Start::Standard) && !self.want_keys && predicate.is_none() {\n"
        start=s.index(marker)
        end=s.index("        }\n",start)+len("        }\n")
        assert name+"(what, game" in s[start:end]
        s=s[:start]+s[end:]
    p.write_text(s)
elif arm=="emit":
    p=root/"crates/cbvault/src/pgn/mod.rs"
    s=p.read_text()
    start=s.index("            Line { mut node, mut force_number } => {")
    end=s.index("            Alternatives { main, alt } => {",start)
    s=s[:start]+"""            Line { node, force_number } => {
                let main = nodes[node as usize].first_child;
                if main == NONE {
                    continue;
                }
                write(out, main, force_number)?;
                match nodes[main as usize].next_sibling {
                    NONE => steps.push(Line { node: main, force_number: false }),
                    alt => steps.push(Alternatives { main, alt }),
                }
            }
"""+s[end:]
    p.write_text(s)
else:raise ValueError(arm)
