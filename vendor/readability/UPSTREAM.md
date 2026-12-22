# Vendored Readability provenance

This directory holds three files of `@mozilla/readability` 0.6.0, exactly as
the npm release ships them, from the upstream revision
`4d5dd0bbe0bfbc44e219dc86865131e79639e30b`:

<https://github.com/mozilla/readability/commit/4d5dd0bbe0bfbc44e219dc86865131e79639e30b>

`FORK.toml` is the machine-readable companion to this document. There is no
patch: `crates/aven-engine/src/reader_mode.rs` compiles the two scripts in as
text, and a test there compares the files with the digests in `FORK.toml`.

## How it is used

- It runs only when the person opens reader mode, in a world of its own in
  the page, never in Aven's interface. It works on a copy of the document
  that has no window, so nothing in the copy loads or runs.
- Its result is data. The page Aven shows is built again from it, element by
  element, from an allow list (`crates/aven-engine/src/platform/reader_mode.js`).
- Two places in it write markup back into the copy: the one that reads an
  image out of a `noscript`, and the one that starts over when it found too
  little. Aven reaches neither. It takes every `noscript` out of the copy
  first, sets a length under which nothing falls, and starts over itself, on
  a new copy, by setting `_flags` in the order upstream clears them.

## Taking a newer version

1. Download the release archive from the npm registry and check it against
   the registry's `integrity` value.
2. Replace the three files, and the version, commit, integrity and digests in
   `FORK.toml` and here.
3. Look at every use of `innerHTML` in the new `Readability.js`, at the retry
   loop in `_grabArticle` and at the `FLAG_` values: the last section relies
   on them.
4. Run the engine's `reader_mode` tests and the interface's `ReaderPage`
   component tests.
