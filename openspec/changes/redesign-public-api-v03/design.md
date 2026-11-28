# Design

- EntityName privately retains borrowed mapped data or owned positioned data;
  display methods decode consistently across formats, and raw access remains
  available for exact comparisons. Header views privately retain storage.
- EntitySource resolves names by entity kind and ID across generations, while
  explicit optional wire-level access remains available. Header traversal uses
  bounded windows and resolves names from the same source, without opening moves.
- Book is the adaptive facade; ScanBook and NativeBook are explicit diagnostic
  strategies. Lookup policy makes pre-validation hit precedence an explicit
  opt-in tradeoff, and normal lookup validates before answering.
- Existing malformed-input and output-parity gates remain mandatory.
