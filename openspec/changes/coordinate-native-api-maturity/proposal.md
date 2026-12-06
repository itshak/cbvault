# Coordinated native metadata expression adapter

Experimental branch based on PR14 945c239. Pin the same unpublished
shared query contracts as PlyByte (4b6b462). No production merge or
changes to PR16 review, PR15 optimization or legacy native scan paths.
Compile metadata expressions before scanning, distinguish event/site,
missing/undecodable and explicit capabilities. Use cached entity
fields, bounded native header windows, reusable scratch and shared
page collector. No move file access or owned game materialization.
