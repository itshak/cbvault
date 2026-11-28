# Redesign public API for 0.3

ADR-008 permits breaking API changes. Consolidate the validated native and
positioned readers, hide ownership/storage variants, replace unsafe classic-only
accessors and establish one default adaptive opening-book entry point. Preserve
wire-level access for consumers that genuinely need it. Retain no legacy alias
solely for compatibility. Target 0.3.0 without publishing until validation.
