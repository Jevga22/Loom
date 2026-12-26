# Skins: replace how a host's screens look, keep how they work

A skin restyles a host's screens without touching their logic. It is a source-only package the host compiles once: component implementations replace named **contract components**, a theme (tokens, colours, font sizes, icon colour roles) restyles everything that reads it, and optional extra screens add small panels such as a drawer.
Core screens never branch on a skin; they call contracts and read tokens.

This page is the engine's model, rules and pipeline, plus how to make a skin by hand or live through an agent. The host's own fields (Telegram's style keys, palette keys, drawer functions) are in `loom docs telegram-skins`; every prelude component and its signature is in `loom docs components`.

[Layers](#skin-layers) · [Contracts](#contracts) · [What a skin may change](#what-a-skin-may-change) · [Implementations](#writing-an-implementation) · [Package](#the-package) · [Inheritance](#inheritance) ·
[Trust](#trust-protected-and-locked-screens) · [Pipeline](#compile-verify-and-cache) · [Performance](#performance) · [Step by step](#make-a-skin-step-by-step) · [With an agent](#make-a-skin-live-with-an-agent) · [Problems](#problems-and-fixes)

## Skin (layers)

```
core screen (.loom)    logic, state, data, events; calls contract components; reads tokens
      │ props in, events out
contract component     a named, versioned API: parameters, events, ids, roles, sizes
      │ resolved at compile time: skin → parent skins → the prelude's default
skin implementation    layout and markup only
      │
theme                  tokens, palette (day and night), font sizes, icon colour roles
      │
host (native)          shows the document, passes window facts, performs side effects
```

| Layer | Owns | Never |
|---|---|---|
| Core screen | State machines, validation, text, sorting, side effects through libraries | Reads the skin's id or branches on it |
| Contract | Parameters, events, element ids, accessibility roles, sizes the host measures | Calls a library or holds business state |
| Skin | Tokens, palette, icon roles, contract implementations, its own added screens | Changes logic, adds host events, changes a locked screen beyond its protected contracts |
| Host | Window facts, measured sizes, navigation, network, alerts | `if skin == …` |

When a screen needs an `if` that only one design would need, a contract is missing: move both branches into a contract component, make the default branch the prelude's implementation, and put the other in the skin.

## Contracts

A contract is a prelude component the core screens call by name, plus an entry that fixes its API. The host lists the entries (Telegram: `contracts.json` in LoomTelegram's resources; `loom skin-contracts --markdown` prints them as a table).

| Field | Meaning |
|---|---|
| `family` | The prelude module that declares the default implementation (`families/<family>.loom`) |
| `version` | An integer. Adding an optional parameter, an event the core already handles or an optional id keeps it; removing or renaming a parameter, a new required id, role or size, or an event a skin must emit raises it |
| `parameters` | Names and defaults, in order. Props are platform-neutral: strings, numbers, booleans, lists, records; a colour is a theme key, an image a theme image name |
| `events` | Event name to the argument counts allowed. An implementation may emit a subset, never another event |
| `ids`, `roles` | Element ids the host, tests and automation find, and the accessibility roles the component must expose |
| `sizes` | Element sizes the host or the caller relies on, as expressions over the parameters |
| `protected` | Whether an official skin may restyle the component inside protected screens |
| `sample` | Props for the probe compile, the contract tests and golden shots |

For a text or search field, use a sample such as `text: $query, placeholder: "Search"`. The compiler gives each distinct binding in the sample one empty string slot during the check. Quoted dollar signs stay literal. The screen owns the actual state. A skin implementation still cannot declare state.

A core screen calls the contract like any component; a skin changes what it draws:

```loom
component CheckoutFooter(title, enabled = true) {
    HStack(spacing: 8) {
        Spacer()
        Text(title).color(enabled ? .accent : .secondary).padding(h: 12, v: 6)
            .onTap { emit("accept") }.id("checkout.accept").accessibility(role: "button")
    }.padding(h: 16, v: 10).fillWidth()
}

VStack(spacing: 0) {
    Text("Order").font(.headline).padding(16)
    CheckoutFooter(title: "Pay")
}
```

## What a skin may change

| Part | How | Reaches |
|---|---|---|
| Contract components | `components`: one implementation per contract, with its version in `manifest.contracts` | Every screen that calls the contract, except sensitive ones; protected and locked screens only for `protected` contracts of an official skin |
| Other prelude components | `components`: a layout override the host rebuilds from bounded numbers (spacing, padding) around `BuiltIn()` | As above |
| Tokens | `style.tokens`: the prelude's shared constants (`pageInset`, `cardCornerRadius`, …) within the host's ranges | Every screen whose source uses the token |
| Colours and fonts | `style.day`, `style.night` (theme colour keys to `#RRGGBB`); host palettes; font size tokens | Through `LoomThemeStyle` on every unlocked screen |
| Icon colours | `theme.icons`: an icon key to a palette role (`accentIcon`, `grayIcon`, …) | Every place the host draws that icon |
| Window style | Host keys (title bar, menus, scroll indicators, wallpaper, motion, toast timing) | The host chrome; the modal chrome and the toast timing around protected and locked screens only from an official chain |
| Added screens | `screens` and `slots`: isolated documents at user trust with a restricted library | Only where the host opens a slot |
| Replacements | `replacements`: a passive layout for a screen whose contract has no host events | That screen, after its contract check |

A skin never changes state, handlers, libraries, data, navigation or the events a screen handles, and never reaches a `meta sensitive` screen.

## Writing an implementation

Rules the composer checks for every implementation:
- Exactly one `component` with the contract's name, and its signature up to `{` token for token: the same parameters and defaults.
- No `state`, `on`, `func`, `import`, `meta` or root views; no library calls (it compiles with no libraries); no text input controls.
- When the default implementation has one root view, keep one root view: callers put modifiers on it.
- `emit` only the contract's events with the listed argument counts. Taps become events; the core screen does the rest.
- Keep the listed ids and roles. Hover, press and animation come from modifiers (`.hover`, `.pressOpacity`, `.animation`, `.transition`).
- `BuiltIn()` draws the next implementation down the chain (the parent skin's, else the prelude's), at most twice. As the only root it splices the parent body in place; elsewhere it becomes a `Group`.

<!-- fragment -->
```loom
component CheckoutFooter(title, enabled = true) {
    if enabled {
        BuiltIn()
    } else {
        Text(title).color(.secondary).padding(h: 16, v: 10).id("checkout.accept").accessibility(role: "button")
    }
}
```

The composer then compiles `Name(sample)` at user trust against the prelude with the implementation appended and checks the result: one root, only listed events with listed arities, every listed id and role. A failure skips that implementation alone; the component falls back to the parent's or the default.

## The package

A skin is UTF-8 JSON (`.tgskin`), checked in as a folder (`manifest.json`, `theme.json`, `style.json`, `palette.json`, `components/<Name>.loom`, `icons/<name>.svg`, screens) and packed into one file; an older one-file `skin.json` still packs. Format 2:

```json
{
  "formatVersion": 2,
  "manifest": {"id": "violet", "name": "Violet", "author": "Me", "platform": "macos", "version": "1.0.0",
               "extends": "desktop-base", "contracts": {"BubbleFrame": 1},
               "minimumBuild": 0, "maximumBuild": 99999999, "minimumLoom": 9, "maximumLoom": 10},
  "style": {"tokens": {"cardCornerRadius": 12}, "day": {"accent": "#7347BE"}, "night": {"accent": "#C3A4FF"}},
  "theme": {"icons": {"chat_header_translate": "accentIcon"}},
  "components": {"BubbleFrame": "component BubbleFrame(b, m, flip = true, torn = false, fly = nil, selected = false) { … }"},
  "screens": {}, "slots": {}
}
```

- `version` is a semantic version of the design; format 1's integer `N` reads as `N.0.0`. `platform` must match the app.
- The build and Loom ranges are inclusive; a package outside them is refused whole with a reason.
- Limits: 2 MiB per package, 128 KiB per source, 2,048 components and contract versions, 32 screens, 32 assets. The resolved prelude stays under 3 MiB.
  Every imported component is probed. The host gives `LoomSkinComposer.compose` a `refusing` closure with the text and the compile steps used so far; when it returns a reason, composing stops before the next probe and the package is refused.

## Inheritance

- `manifest.extends` names one parent: an official skin bundled with the app or an installed package of the same platform. Chains are at most 4 deep and have no cycles.
- Tokens, colours, window keys and icon roles cascade by key: the parent's, then the child's on top; `null` removes a key and inherits the default again.
- Components resolve by name: the skin's implementation, else the nearest ancestor's, else the prelude's. `BuiltIn()` reaches one step down.
- Resolution happens once, when the skin compiles. The result is one prelude text (each ancestor's implementations appended inside the family module that declares them) and one merged style. Nothing is looked up at run time.

## Trust: protected and locked screens

| Skin | Source | Reaches |
|---|---|---|
| Official | Bundled with the app or delivered signed (Ed25519 over a fixed prefix and the exact bytes) | Every non-sensitive screen. Inside protected and locked screens only its `protected` contracts, through the protected prelude |
| Imported | A user file or an agent's draft | Unlocked, non-sensitive, unprotected screens; restricted added-screen capabilities |

- A protected screen is one the host lists (`LoomSkinPolicy.isProtected` in Telegram). A locked screen (`LoomScreenResolver.lockedScreen`: sign-in, passcode, recovery, payments, wallet, privacy, confirmation alerts and toasts in Telegram) refuses every change to its source: overrides, user components, agent edits, skin replacements.
  For a skin it is a protected screen: it may take the official chain's `protected` contract implementations, which change how a part looks and never what the screen does.
- What keeps a skin out of the logic of a protected or locked screen:
  - **Components only.** The screen compiles with the built-in prelude plus official `protected` implementations. No tokens, replacements, slots or extra screens. Built-in icons and palette stay. Calls from protected implementations to unprotected contracts use built-ins. Skin-only colours resolve to built-in keys, so protected implementations use `"#day|#night"` literals.
  - **Presentation only.** Every implementation passed the contract checks: no state, handlers, functions, imports or libraries, only the contract's events with their arities, its ids and roles.
  - **Official only.** Only official layers implement `protected` contracts, and an official package is bundled or signed. An imported skin without an official parent's protected prelude leaves these screens untouched.
  - **Same screen contract.** The recompiled document must keep the bundled document's state, library use and screen contract, or the bundled one shows (`userPreludeFallback`).
  - **Gates.** The skin×screen matrix runs each protected screen's tests with each official skin's protected prelude, and its goldens pin the pixels.
- Documents with `meta sensitive` never take a skin, official or not, and user components never reach a locked screen.
- An imported child of an official parent keeps the parent's protected implementations.
- An agent's draft is always imported: it never implements a protected contract and never skips the probe.

## Compile, verify and cache

1. The host hands the package and its ancestors' bytes to the out-of-process compiler; nothing is parsed in the app.
2. The compiler validates the manifest and style. Only these refuse the whole package; the current skin stays.
3. Each layer composes, root first: parse, signature, contract version, presentation rules, probe. Failures go to `failures` as `component.<Name>` (or `component.<layer>.<Name>` for an ancestor) with a `line:column:` position in the implementation, and the component falls back. Official layers verified before signing skip the probe in the app; imported layers never do.
4. Added screens and replacements compile on their own at user trust, each with its own failure entry.
5. The reply holds the resolved prelude, the protected prelude, the merged style and theme, the compiled screens and the failures.

Applying a skin sets the resolver's skin. The user prelude worker recompiles the screens the change affects, off the main thread, two at a time, open screens first, and caches the bytes keyed by the ABI, the trust, the prelude's hash and the screen's source.
A screen whose source uses no changed component or token is served unchanged, without a compile. Until a screen's copy is ready it shows its served document; when the copy arrives the open screen reloads in place and keeps its state.
A screen whose recompile fails or breaks its state contract shows its served document alone. Switching back is a cache hit; the built-in look has no prelude and compiles nothing.

Resolved documents are retained per screen once verified (up to 16 documents and 12 MiB), so repeated opens read, verify and decode once; memory pressure drops them.

**The rule:** a bad skin never breaks a screen. A broken component falls back to its parent, then the default; a broken screen recompile falls back to the served screen; a broken package leaves the current skin in place.

## Performance

- Rendering a skinned screen costs what the built-in screen costs: resolution is compile time, and the theme style is computed once per theme and reused.
- Switching skins compiles each affected screen once, in the background; launching with a skin reuses the cache.
- Keep implementations as flat as the default: every extra container is a node in every row that uses it. Prefer tokens and colours over a component override when they can express the change.
- In lists, don't add per-row `.animation`, shadows or blur the default doesn't have; measure before and after with the host's Release labs.

## Make a skin step by step

1. **Choose a parent.** A desktop design extends the host's desktop base; a colour-only skin extends nothing.
2. **Set the theme first.** Tokens, day and night colours, icon roles. Check the result before writing any component.
3. **Find the contract** that draws the part you want: `loom skin-contracts --markdown`, `loom docs components`, or the element id in the screen's tree (`loom tree <screen>`). Read its default with `loom docs <Name>`.
4. **Implement it** in `components/<Name>.loom` with the exact signature, and add `"<Name>": <version>` to `manifest.contracts`. Start from `BuiltIn()` and change one case.
5. **Verify.** Pack the folder, run the host's skin gate (Telegram: `tools/skins/verify <id>`: composition, contract checks, the core screens' tests with the skin, golden shots day and night) and read the failures: each names the component and the position.
6. **Look at it** day and night, in the shots and in the running app, and fix what the pictures show.

## Make a skin live with an agent

A host that exposes skin tools to agents (Telegram: the `loom_skin_*` MCP tools of a Debug or direct-download build with Allow AI Tools on) gives each paired tool private drafts. A draft is an imported skin: the same compiler, probe, fallback and trust rules as a file the user imports.

1. `loom_skin_create {"skin": "violet", "template": "desktop-base"}` starts a draft that extends an official skin (`template: "empty"` starts from nothing; `brief: "airy rounded violet"` picks starter tokens).
2. `loom_skin_contracts {"query": "bubble", "skin": "violet"}` finds the contract, its signature, events and ids, and which layer implements it now. `loom_component {"name": "BubbleFrame"}` prints the default.
3. `loom_skin_set_tokens {"skin": "violet", "style": {"palette": {"day": {"accent": "#7347BE"}}}, "theme": {"icons": {…}}}` merges theme values; `null` removes one.
4. `loom_skin_override {"skin": "violet", "component": "BubbleFrame", "source": "component BubbleFrame(…) { … }"}` writes an implementation and records its contract version. The reply lists `problems` with `line` and `column` in your source when it doesn't compose; fix and write again.
5. `loom_skin_preview {"skin": "violet"}` applies the draft live in every window. From then on every successful edit of that draft re-applies it (`live: true` in the reply): the affected screens recompile in the background and reload in place within seconds.
6. `loom_skin_screenshot {"skin": "violet", "screens": [...]}` renders screens offline, day and night, with sample data.
7. `loom_skin_reset {}` ends the preview and returns to the user's own choice. `loom_skin_export` returns the skin as a folder of files to keep; `loom_skin_delete` removes the draft.

The agent never signs, never writes an official skin, and never implements a protected contract, so its drafts change no protected or locked screen; the user's saved choice changes only when the user picks a skin.

## Problems and fixes

| Failure | Fix |
|---|---|
| `Keep the contract's parameters and defaults exactly` | Copy the signature from `loom docs <Name>` or `loom_component` |
| `Name the contract version of X in manifest.contracts` | Add `"X": <version>`; the agent tools do it for you |
| `X implements contract version 1, the app has 2` | Update the implementation to the new contract and its version |
| `X frames protected screens, so only official skins implement it` | Leave it to the official parent; restyle it through tokens |
| `Write exactly one component: no state, on, func, import, meta or root views` | Move logic out; keep presentation and modifiers |
| `X doesn't compile with the contract's sample props` | Read the inner `line:column:`; the sample may pass `nil` for optional records, so guard them |
| An event or id error | Emit only the contract's events; keep every listed `.id` and role |
| A screen looks unchanged | It is sensitive, or protected or locked and the component isn't a `protected` contract of an official layer, its source doesn't use the component, or the implementation failed: read `failures` |
