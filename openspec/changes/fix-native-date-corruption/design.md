## Decisions
The native packed-date encoding defines zero as unknown. All other
components reach the common date validator, which already distinguishes
invalid calendar dates and contradictory partial components. Do not
invent a new corruption policy. Add classic/2CBH generated fixtures for
absence, year-only dates, malformed months and invalid leap days.
NativeQueryError preserves the original typed cause via Error::source.
