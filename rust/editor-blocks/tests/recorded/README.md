Cases recorded from the block editor of telegram-macos (`packages/RichTextEditorViews`) on Linux. Each file
is one case, one JSON object per line: line 1 is the document after it was set, each further line is one
command and the state after it. The commands are chosen by the recorder's author; the states are what the
Swift editor answered.

The recorder is on the branch `block-editor-recorder` of https://github.com/farmneft/telegram-macos, commit
ae686bc01, on `loom` 4e9e25f06. The model it recorded with is `RichTextEditorCore` of telegram-ios
d62a89b342, not of the commit the app pins (3424044f).

To record again, after the usual build of the app on Linux, in `packages/RichTextEditorViews`:

```
export TELEGRAM_ENGINE=<telegram-ios checkout> LOOM_HOST_LIBRARY=/nonexistent
RECORD_DIR=out swift test --filter 'RecordStepsTests/testRecord$'
for s in $(seq 1 60); do RECORD_SEED=$s RECORD_DIR=out swift test --skip-build --filter 'RecordStepsTests/testRandom$'; done
```

`lines-*.jsonl` come from the recorder's commit bb86c5e72, with `testLines$` and `testLinesRandom$` for seeds 1
to 20. Their keys up, down, line start and line end also say what the layout knew before them: `lines`, for every
text `at` (where it starts) and `starts` (where each line starts, in UTF-16 units from `at`), and for up and down
`x`, the x the editor aims for, and `vertical`, the layout's answer. The line widths come from stand-in fonts.

`cargo test -p loom-editor-blocks` reads every `.jsonl` file of this folder.
