## [0.0.9](https://github.com/sam-ruff/icedwright/compare/v0.0.8...v0.0.9) (2026-12-01)

### Performance Improvements

* reuse renderers between harnesses on a thread, and parse trace trees and build steps across cores ([5ac073f](https://github.com/sam-ruff/icedwright/commit/5ac073fbe1dc2e75fa1ad73c447e8bec54c2e0cf))

## [0.0.8](https://github.com/sam-ruff/icedwright/compare/v0.0.7...v0.0.8) (2026-12-01)

### Features

* **remote:** set_value walks a focusable slider with the keyboard ([04f702a](https://github.com/sam-ruff/icedwright/commit/04f702a567d33051ef320b7dfabdf98396683248))

### Bug Fixes

* **probe:** answer a tree with the generation its collection read ([0ffe7da](https://github.com/sam-ruff/icedwright/commit/0ffe7da8654835d67ce3bced73cae25412479244))

## [0.0.7](https://github.com/sam-ruff/icedwright/compare/v0.0.6...v0.0.7) (2026-12-01)

### Features

* **actions:** set_value walks a focusable slider with the keyboard ([09b838d](https://github.com/sam-ruff/icedwright/commit/09b838d817c3a127c34eff737cbf05d500d0baba))
* **probe:** report a slider's step beside its range ([f45b1a9](https://github.com/sam-ruff/icedwright/commit/f45b1a9c34ea4e1182231c3cd70da612ec7623b2))

## [0.0.6](https://github.com/sam-ruff/icedwright/compare/v0.0.5...v0.0.6) (2026-12-01)

### Features

* **semantics:** let an app narrow a component's role on the same control ([f705e94](https://github.com/sam-ruff/icedwright/commit/f705e94c93c8ae638f19a00543db5d9ce9835f36))

### Bug Fixes

* **snapshot:** hide the caret of a component that declares iced's caret clock ([d264751](https://github.com/sam-ruff/icedwright/commit/d264751dba65a4d6ede06e9d65b0441645059dee))
* **xtask:** give the determinism run's overloaded pass a hang bound that fits its load ([dfc0d5a](https://github.com/sam-ruff/icedwright/commit/dfc0d5a9e15223cbf671771d2dcd2aeeec6ef202))

## [0.0.5](https://github.com/sam-ruff/icedwright/compare/v0.0.4...v0.0.5) (2026-11-30)

### Features

* **studio:** place timeline steps by virtual time, with a ruler and hover previews ([64c0ca8](https://github.com/sam-ruff/icedwright/commit/64c0ca894b5ed6d1c42bdc5f18c22b2c7df35edb))

### Bug Fixes

* give must_use on accessors a reason, which old and new clippy both accept ([34fb553](https://github.com/sam-ruff/icedwright/commit/34fb553345248336553a892e868ae27c200ade71))
* **harness:** end a wait when an app timer fires on a widget timer's instant ([45304a2](https://github.com/sam-ruff/icedwright/commit/45304a25754174f2e5bb6a941872eec629457d27))
* **harness:** name source files with forward slashes on every platform ([1471ddb](https://github.com/sam-ruff/icedwright/commit/1471ddbcc807a1721814fdefcce02b7c692d5e2d))
* **icedwright:** draw one random seed per test path, so a test asking twice gets the seed it printed ([a2bf2ee](https://github.com/sam-ruff/icedwright/commit/a2bf2ee93b6cda21b8fac4b3a2671ca26bfe8496))
* **icedwright:** find the target directory in cargo's newer build directory layout ([0bece26](https://github.com/sam-ruff/icedwright/commit/0bece26c4b1bafd2e4b21fb594bff5e593d85a35))
* **macros:** pass by-value fixtures without a clone call clippy flags on Copy types ([01076ce](https://github.com/sam-ruff/icedwright/commit/01076ce11983cade75de8f479b2bb80783632a90))
* **probe:** give must_use on the key streams a reason ([971ca25](https://github.com/sam-ruff/icedwright/commit/971ca257d68ab477066d03c57de3a5230f1a2ca9))
* **xtask:** read the MCP tools snapshot from a CRLF checkout ([bc78ef5](https://github.com/sam-ruff/icedwright/commit/bc78ef52a92a7e27caae0dbe95ed571f3e386fc1))

## [0.0.4](https://github.com/sam-ruff/icedwright/compare/v0.0.3...v0.0.4) (2026-11-30)

### Features

* **studio:** use iced-cube's timeline and image compare ([3d0146d](https://github.com/sam-ruff/icedwright/commit/3d0146d28daf00269583c7ab8ea0873a0741b418))

### Bug Fixes

* **audit:** record layer readings over the focused node so focus-not-obscured sees overlays ([00ae120](https://github.com/sam-ruff/icedwright/commit/00ae12095f9971e9ed0276d7baddc89a42bd1f8b))
* build the headed link's frame imports only where the Unix link uses them, and give the Windows job time to compile ([043bbcc](https://github.com/sam-ruff/icedwright/commit/043bbcc3c06908f80f1fde36ccde4d272cba6097))
* **check:** carry modifiers held with keyboard().down into pressed keys, typing and clicks ([bcb41a4](https://github.com/sam-ruff/icedwright/commit/bcb41a4ea214743bcb73f3c54a5c926d03e30cc5))
* **check:** keep presses 6 px times max_widget_scale apart when placing clicks ([08ac171](https://github.com/sam-ruff/icedwright/commit/08ac1714f4fcd175af70a94997cc9d9a6fe65d56))
* **cli:** find the default output directory through cargo metadata so build.target-dir is followed ([dfae761](https://github.com/sam-ruff/icedwright/commit/dfae761b7269cbf5814e3e861b2f13fe508128aa))
* **harness:** drop the unused began argument from Harness::wait ([337d9e6](https://github.com/sam-ruff/icedwright/commit/337d9e6fee4f248300180862cee6e27c417222eb))
* **harness:** give Mouse::click its own MouseClick options, without the locator options it ignored ([f55279d](https://github.com/sam-ruff/icedwright/commit/f55279df6cdbe04de2e77493d5beb254680d09b7))
* **harness:** hold blocking work spawned from update until the turn's app calls are done ([9e80bfa](https://github.com/sam-ruff/icedwright/commit/9e80bfa8457546d1dd962f396deaf8d0ec96d95f))
* **harness:** make a zero hang window unrepresentable with HangWindow ([e8e9a47](https://github.com/sam-ruff/icedwright/commit/e8e9a47a6507e51dde3abadac54ec28e4b35e8f2))
* **harness:** trace next_frame as a step of its own ([a3f491a](https://github.com/sam-ruff/icedwright/commit/a3f491af625b2c9ad7c78a7747c142496e71044f))
* **insight:** read nextest's retried attempts, flaky passes and leak failures ([3d572f5](https://github.com/sam-ruff/icedwright/commit/3d572f5d137dd3b19c99033407e594cf7d5eff2e))
* **locator:** keep both sides of an or inside the outer matches when chained with locator ([d546876](https://github.com/sam-ruff/icedwright/commit/d546876fd8580f6ef45d40b746f4bd0a21316e9b))
* **macros:** name the fix when chord! is given a char literal, raw string or other literal ([1480e83](https://github.com/sam-ruff/icedwright/commit/1480e83501f4f86910ca86277e713bfa63a9ec1d))
* **mcp:** answer initialize with a protocol version the server speaks ([fe37961](https://github.com/sam-ruff/icedwright/commit/fe379616008b044844b43a8e4f55c1cc49a41eb7))
* read CI the same way everywhere, so CI=0 and CI=false are not CI ([53f09c9](https://github.com/sam-ruff/icedwright/commit/53f09c93e8d8b69107b1c663b33dcba11aaf7eb0))
* **remote:** build on Windows, with the Unix transport and launcher behind cfg(unix) and Unsupported elsewhere ([ec709f0](https://github.com/sam-ruff/icedwright/commit/ec709f07c242e63fcf483d6924cc0e18765bde81))
* **remote:** report an app that dies at boot as exited, waiting for it to be reaped ([ccf98b9](https://github.com/sam-ruff/icedwright/commit/ccf98b9c7ad888bb8e571c2b18a94e7563512ee3))
* **studio:** build on Windows, where headed mode reports it has no socket ([0e052f1](https://github.com/sam-ruff/icedwright/commit/0e052f13a951b68e55024258b4b9a08aaff336ae))
* **studio:** follow cargo icedwright's output directory for every default ([e83df28](https://github.com/sam-ruff/icedwright/commit/e83df28637dbddfc710f091c4da11dc170480153))
* **studio:** give the Timeline slider the track's bounds ([397a741](https://github.com/sam-ruff/icedwright/commit/397a741f1fb1114e7d354b5a753e080d932c277f))
* **studio:** hold each headed test's frame for its own slow-motion time ([9d6ff97](https://github.com/sam-ruff/icedwright/commit/9d6ff9733fdaa98f950ce2cfc5d1b05919082f7f))
* **trace:** keep a failing step's frames under ActionsOnly so the size cap cannot drop what it saw ([6f3fe07](https://github.com/sam-ruff/icedwright/commit/6f3fe0761711252506cb26a912da3cb61ef0ad13))

### Performance Improvements

* **icedwright:** share each task's message text with its task infos instead of copying it every turn ([894eb65](https://github.com/sam-ruff/icedwright/commit/894eb65fca2ac558af3448e2330464f6ae5ed610))
* **locator:** compare text without copying and walk a scope's starts with one set of flags ([b0f053e](https://github.com/sam-ruff/icedwright/commit/b0f053e90afad70829ace08d8c8d93770c8ed46e))
* **studio:** open and step through large traces quickly ([d3acee8](https://github.com/sam-ruff/icedwright/commit/d3acee8fd488705b56176d3b72f67a7662d25b16))

## [0.0.3](https://github.com/sam-ruff/icedwright/compare/v0.0.2...v0.0.3) (2026-11-29)

### Features

* **probe:** add synthetic_keys, a stream of the keys a remote client sends ([3e62f3b](https://github.com/sam-ruff/icedwright/commit/3e62f3b49aae7a43250d0a50d3754db3deeb1427))

### Bug Fixes

* **actions:** move the caret by grapheme when selecting a range of a text field ([eacb4f6](https://github.com/sam-ruff/icedwright/commit/eacb4f6527e675c6528f6f53a7acd3d4555109a1))
* **actions:** refuse a drag whose target is in another window ([3306b31](https://github.com/sam-ruff/icedwright/commit/3306b3177628d0588e6ce3d62092668af49c4e39))
* **actions:** say the input was sent, not a click, when set_value's value never reads back ([93e9853](https://github.com/sam-ruff/icedwright/commit/93e98533c6c62a4c60eb6ea9151466b255daa0e8))
* **actions:** treat a mixed check box as neither checked nor unchecked, so uncheck clicks it ([7a10a5e](https://github.com/sam-ruff/icedwright/commit/7a10a5eba8e47f962a2eaa8943da771f1fa2891b))
* **audit:** check keyboard reachability only in the window whose focus was walked ([a57fd7d](https://github.com/sam-ruff/icedwright/commit/a57fd7d3ff6b7c6472e131187461bc322d9086c1))
* **audit:** measure target spacing without panicking on a malformed rectangle ([8cc9ea4](https://github.com/sam-ruff/icedwright/commit/8cc9ea49e13b381be771a833bbf2c3bda27042e7))
* **check:** name the closing slash, not a quote, when text follows a regex in a template ([8590f27](https://github.com/sam-ruff/icedwright/commit/8590f2751a97b52f282f52b278492e6c03390689))
* **cli:** list a failing test's trace once when the trace directory is relative ([7d1a7ac](https://github.com/sam-ruff/icedwright/commit/7d1a7ac98bc3f85bdcef05e2f5bf46bef84a4041))
* **cli:** open studio's review mode for review --studio ([d303106](https://github.com/sam-ruff/icedwright/commit/d3031060ff026ae3de1b4c20a3b32c3eb1b4c6fa))
* **harness:** clear every error a turn raised, so a later step is never failed by an earlier one ([18c2249](https://github.com/sam-ruff/icedwright/commit/18c224948dfd7c092788635061a88164b366abe6))
* **harness:** count a task pattern as used when it matches a task, even if a newer rule decided ([399834d](https://github.com/sam-ruff/icedwright/commit/399834d2b501bd6cc79f7d9ead517a76fa7bc2e8))
* **harness:** deliver a widget timer that is already due on the next frame, so a widget asking again cannot spin the clock still ([fdb9db1](https://github.com/sam-ruff/icedwright/commit/fdb9db1dc87a77ce73815057b358226f6d3b8599))
* **harness:** end the longest waits at a far-future horizon instead of overflowing tokio's clock ([1f96ddb](https://github.com/sam-ruff/icedwright/commit/1f96ddbc58973cec61dfd0620834e6b3ecdec7f1))
* **harness:** fail to boot when the configured preset does not exist, instead of booting normally ([b052151](https://github.com/sam-ruff/icedwright/commit/b052151ee3a652735bd96e1efb01c8d371a7b160))
* **harness:** let advance and next_frame return at their target while a declared source is live ([1871b7e](https://github.com/sam-ruff/icedwright/commit/1871b7e7726a5fdc9931c12b8d35ed334f47a9b5))
* **harness:** list each started task name once in a NoTask error ([85d471a](https://github.com/sam-ruff/icedwright/commit/85d471ac612fd5f6e5528c0da8b2c910cef9ecba))
* **harness:** rewrite an output root in trace messages only where it ends at a path boundary ([2d88f61](https://github.com/sam-ruff/icedwright/commit/2d88f61a4e998194f2022be57bb3b40dcf27957e))
* **harness:** say which windows were open when wait_for_window times out, instead of claiming none was ([86f6316](https://github.com/sam-ruff/icedwright/commit/86f63164aabbe32206701aba6a0b92697a4a9605))
* **harness:** treat a watchdog budget past the end of the clock as never running out ([370c5ff](https://github.com/sam-ruff/icedwright/commit/370c5ff19f68c3aa3fe663b53641a5f00adecb1f))
* **harness:** write the trace of a test that fails after its last step passed ([04fddc9](https://github.com/sam-ruff/icedwright/commit/04fddc9d0fc4706f96d46d91a37f8acadd3b7aef))
* **insight:** give output nextest prints under a status line to that test ([1a09c5b](https://github.com/sam-ruff/icedwright/commit/1a09c5bff3c97bb97a18436f7aac2511e113ce6a))
* **insight:** stop counting the failures nextest repeats after its summary ([18e3305](https://github.com/sam-ruff/icedwright/commit/18e330558494aedb5944d283d4c84ce594586194))
* **locator:** end bare attribute text at the closing bracket ([c9dbbaa](https://github.com/sam-ruff/icedwright/commit/c9dbbaa71cbfd05fae932101e92255e4bad36cab))
* **locator:** keep near_within distances to ones a selector can print and parse back ([256639b](https://github.com/sam-ruff/icedwright/commit/256639b2c92871d4d3bf3597317a9c0c31f0dace))
* **locator:** offer the whole-name hint only when the whole name matches something ([a4c88b3](https://github.com/sam-ruff/icedwright/commit/a4c88b3ca5e3c69932bdb4f5b7564e3c016e4cb5))
* **locator:** report a role mismatch only when the as-role step itself found nothing ([79c56e3](https://github.com/sam-ruff/icedwright/commit/79c56e347387c0ba3c2333d1990472c0fcde79c7))
* **locator:** search the other side of an or from where the locator starts, so has keeps it inside each candidate ([13bac8b](https://github.com/sam-ruff/icedwright/commit/13bac8b1dd2145fc30493a3f1f379b1b92921dae))
* **mcp:** attach by app name only to that app's own socket ([a0b6c8c](https://github.com/sam-ruff/icedwright/commit/a0b6c8cc8e68bb25dd56fbea388c9738cd723f89))
* **plugin:** leave the plugin version out so updates follow the repository's commits ([956063d](https://github.com/sam-ruff/icedwright/commit/956063d24bf2a44762fd760368115f1bb6deab8b))
* **release:** fail the probe-line tag step when the tag cannot be made or pushed ([5d411c9](https://github.com/sam-ruff/icedwright/commit/5d411c9816cc7d4d12b5b75fd4a46adc4f92da19))
* **remote:** keep the probe's refusal in the stderr tail before reporting it ([4b38086](https://github.com/sam-ruff/icedwright/commit/4b38086e3059745ceb1af2cf27440300e70a54c4))
* **semantics:** keep the text under a zero-size group in its ancestors' text ([3013f32](https://github.com/sam-ruff/icedwright/commit/3013f329cfae4516c451f8dd02ff94fccfd1508c))
* **semantics:** stop a read tree doubling the text of a content-named node with children ([4e2c6f4](https://github.com/sam-ruff/icedwright/commit/4e2c6f4f27dadea627301a9edcbe242dbdb542c2))
* **snapshot:** let max_diff_pixels or max_diff_ratio loosen a comparison when set alone ([9cbc6f1](https://github.com/sam-ruff/icedwright/commit/9cbc6f150b3492216899c85d12c5353f0a7be856))
* **studio:** find traces under CARGO_TARGET_DIR as cargo icedwright does ([b2110a7](https://github.com/sam-ruff/icedwright/commit/b2110a786c6abf373ca01a75e748e27c645b1da3))
* **studio:** keep a headed run's scale factor when saving it as a trace ([7d5ebf5](https://github.com/sam-ruff/icedwright/commit/7d5ebf593c36fe0543f4f64eb3d6c987b80c29ee))
* **studio:** show a headed test that connects once the shown one has ended ([646806c](https://github.com/sam-ruff/icedwright/commit/646806cc3448454f0d3b6a575d59a64eec6b1c68))
* **studio:** step only between the actions the filter lists ([b5a8851](https://github.com/sam-ruff/icedwright/commit/b5a8851f3636daaae2511c1f4cd11a3d9dad4dc6))
* **studio:** wait for the review list to reload before the next decision ([b9bea66](https://github.com/sam-ruff/icedwright/commit/b9bea6678774f2b01c3bc45c84f71d04e9681f80))
* **trace:** refuse a blob hash with a sign in it as a bad hash ([20888bf](https://github.com/sam-ruff/icedwright/commit/20888bf38cfaff2de8867ac15b3f7089ee7587aa))
* **types:** suggest the key a modifier alias names, show non-ASCII characters as written in chord errors, and list the escapes the grammar takes ([6dae926](https://github.com/sam-ruff/icedwright/commit/6dae92651697db0a557065e0c112abaa052e5ae2))

## [0.0.2](https://github.com/sam-ruff/icedwright/compare/v0.0.1...v0.0.2) (2026-11-29)

### Features

* **cli:** read traces, run tests, list pending snapshots and show coverage from a terminal ([21d9611](https://github.com/sam-ruff/icedwright/commit/21d9611d375206e9814debecafb307e218dae907))
* **harness:** record what each step did for studio, and extend the headed link ([b57b37e](https://github.com/sam-ruff/icedwright/commit/b57b37ed464fcc4ea0ae444b1ba9d62f30b41b0d))
* **studio:** a Playwright-style trace viewer, headed inspector and design system ([79f0a4d](https://github.com/sam-ruff/icedwright/commit/79f0a4d8e3acb4d7658f75abe2cb7d8f169b4c8e))
* **studio:** filmstrip in step order with ruler breaks, a taller snapshot, badges inside the frame and one marker style with the CLI ([ab7c631](https://github.com/sam-ruff/icedwright/commit/ab7c631c7114576545490782dafc5d5704495ef9))
* **studio:** rework studio after the UI and UX review ([9bea932](https://github.com/sam-ruff/icedwright/commit/9bea932c982ad7e8b57e0de40b7058884fbe60e5))
* **studio:** second review round: clipping, test runner, filmstrip ruler and saving ([297cc76](https://github.com/sam-ruff/icedwright/commit/297cc76cf7efafc61984b000408efc036b77b863))
* **studio:** show each step's effect and mark its input by kind ([e49e534](https://github.com/sam-ruff/icedwright/commit/e49e5349bcaa9b58b9dd702c9fa1068de5d35a29))
* **trace:** keep a call log per step and the files a test attaches ([ef938a7](https://github.com/sam-ruff/icedwright/commit/ef938a76e752359a40b36ddefa4e94a82224a16c))

### Bug Fixes

* **actions:** check a wide check box or radio button on its box, not the middle of its label ([e271783](https://github.com/sam-ruff/icedwright/commit/e27178306f947147ea95a2cf5682a9b1e43581b0))
* **harness:** draw a failed expect's screenshot without the caret ([75d93f0](https://github.com/sam-ruff/icedwright/commit/75d93f0ee7788d04baccf0c73993cb7e83859edc))
* **harness:** record a frame for every step in every trace mode, and send the boot frame to studio ([4237692](https://github.com/sam-ruff/icedwright/commit/4237692f14ddd1422dc21f756e4e49b8c6c58b1e))
* **studio:** drop the panel and stage shadows that smeared on real redraws ([ece2b2e](https://github.com/sam-ruff/icedwright/commit/ece2b2e011854685bd6c325da59799def6f10cd7))
* **studio:** forget a queued pause once a paused test is answered ([e8fc937](https://github.com/sam-ruff/icedwright/commit/e8fc937759952ee8b3297628783a136d31b46c66))
* **studio:** keep every headed step's frame, and fill unchanged frames in older traces ([7553b57](https://github.com/sam-ruff/icedwright/commit/7553b57475fad95af75bade33287ffaf982a98cd))
* **studio:** leave the writer's version out of the trace header ([c8e2ba1](https://github.com/sam-ruff/icedwright/commit/c8e2ba174b9441dbff18b029f1903657df8cdf3f))
* **trace:** give a step that drew nothing new the unchanged frame as its frame after ([3be9179](https://github.com/sam-ruff/icedwright/commit/3be917915b080de270f83646a3395d2c4f25c333))
