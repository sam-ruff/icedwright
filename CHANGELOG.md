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
