# GitHub 上的多 Agent Skills 管理工具调研

2026-12-31 · 为 [My Skills 管理与扫描需求](./Skills管理与扫描需求.md) 提供产品决策依据

**建议先看三款。** 看 [Skills Manager 的项目工作区](https://github.com/xingkongliang/skills-manager/blob/28c9f62effb865aeb22849f6d199db50769eb0c8/assets/demo/project-workspace.png)，了解一个项目如何向多个 Agent 分发技能。看 [Kitter 的项目可用性视图](https://github.com/what1f/kitter/blob/8b23e594916c7fae1c8af8a7dd7c502633a12ff3/assets/readme/project-effective-skills.zh-CN.png)，了解怎样解释技能来源。最后看 [Skill Deck 的跨项目复制](https://github.com/Hccake/skill-deck/blob/8055352ce6d55eb8310d81604bb591dc4a8cd60f/docs/images/copy.png)，了解多目标操作如何确认。

三者已覆盖相当多的基础需求。My Skills 最有价值的方向是让已有大量项目和零散技能的用户，在不迁移文件的情况下建立全机清单，直接看懂同一份技能被谁使用，再安全地把它分发到其他位置。

## 1. 筛选结果

检索中英文关键词，初筛 18 个仓库的项目说明。下表保留 9 个有直接借鉴价值的工具，按产品问题排序。星数、最新正式 Release 和日期取自调研日 GitHub API，日期按 UTC。正文的源码和图片链接固定在调研时的默认分支提交，可能包含尚未发布的改动。未逐款安装或验证运行效果。

| 项目 | Stars | 正式版本与发布日期 | 最值得看 |
| --- | ---: | --- | --- |
| [xingkongliang/skills-manager](https://github.com/xingkongliang/skills-manager) | 8,356 | [v1.51.0](https://github.com/xingkongliang/skills-manager/releases/tag/v1.51.0) · 2026-12-25 | 技能库与项目双向流转 |
| [what1f/kitter](https://github.com/what1f/kitter) | 316 | [v2.1.2](https://github.com/what1f/kitter/releases/tag/v2.1.2) · 2026-12-22 | 发现来源与预计可用范围 |
| [Hccake/skill-deck](https://github.com/Hccake/skill-deck) | 37 | [v1.10.0](https://github.com/Hccake/skill-deck/releases/tag/v1.10.0) · 2026-12-15 | 跨项目复制和写入去重 |
| [RealZST/HarnessKit](https://github.com/RealZST/HarnessKit) | 534 | [v1.19.0](https://github.com/RealZST/HarnessKit/releases/tag/v1.19.0) · 2026-12-29 | 父目录扫描与项目切换 |
| [Victor-770/skills-manager](https://github.com/Victor-770/skills-manager) | 3 | [v0.10.0](https://github.com/Victor-770/skills-manager/releases/tag/v0.10.0) · 2026-09-06 | 嵌套发现和批量复制 |
| [yibie/skills-manager](https://github.com/yibie/skills-manager) | 480 | [v3.0.0](https://github.com/yibie/skills-manager/releases/tag/v3.0.0) · 2026-12-22 | 真实客户端兼容性验证 |
| [runkids/skillshare](https://github.com/runkids/skillshare) | 3,947 | [v0.38.10](https://github.com/runkids/skillshare/releases/tag/v0.38.10) · 2026-12-27 | 按项目分发和团队复用 |
| [vercel-labs/skills](https://github.com/vercel-labs/skills) | 45,923 | [v1.13.1](https://github.com/vercel-labs/skills/releases/tag/v1.13.1) · 2026-12-29 | 来源、锁文件和本地改动 |
| [MichengAI/dsh-skills-manager](https://github.com/MichengAI/dsh-skills-manager) | 713 | [v1.5.30](https://github.com/MichengAI/dsh-skills-manager/releases/tag/v1.5.30) · 2026-12-29 | 第三方来源与工作区隔离 |

热度只能说明关注度。以 [OpenSkills](https://github.com/numman-ali/openskills) 为例，其重点是安装技能并把技能列表同步到指令文件。[jiweiyeah/Skills-Manager](https://github.com/jiweiyeah/Skills-Manager) 和 [crossoverJie/SkillDeck](https://github.com/crossoverJie/SkillDeck) 值得研究全局多端分发。我们优先选择能解释项目发现、项目归属和跨项目变更的工具。注意多个同名项目，引用时应保留作者。

## 2. 扫描同一个父目录，工具会找到什么

以下比较依据公开实现推演，方便后续用同一批目录做实机测试。

```text
work/
├── shop/.git/
├── shop/.agents/skills/review/SKILL.md
├── shop/api/.claude/skills/test-api/SKILL.md
├── notes/.claude/skills/summarize/SKILL.md
├── empty/.agents/skills/
├── plain/.git/
└── templates/skills/example/SKILL.md
```

| 工具 | 项目发现依据 | 对这个例子的影响 |
| --- | --- | --- |
| [xingkongliang 的扫描入口](https://github.com/xingkongliang/skills-manager/blob/28c9f62effb865aeb22849f6d199db50769eb0c8/src-tauri/src/commands/projects.rs#L912-L929) · [递归规则](https://github.com/xingkongliang/skills-manager/blob/28c9f62effb865aeb22849f6d199db50769eb0c8/src-tauri/src/core/project_scanner.rs#L273-L329) | 在所选根向下最多 4 层寻找已知 Agent 的技能目录，命中后停止向内查找 | 对已配置的路径，即使空目录也可能入选。发现 shop 后，本轮不会再把 api 作为单独候选 |
| [Victor-770 的扫描逻辑](https://github.com/Victor-770/skills-manager/blob/fe87948eb26f0749b7ca6e00bb4741ab149d36b4/src-tauri/src/commands/discover.rs#L964-L1056) · [深度设置](https://github.com/Victor-770/skills-manager/blob/fe87948eb26f0749b7ca6e00bb4741ab149d36b4/src-tauri/src/commands/discover.rs#L445-L506) | 普通项目要有技能才收录，命中后继续向下，深度上限 8，支持取消 | 可同时找出 shop 和 api，空目录不会成为普通项目。还需判断 api 是独立项目还是子作用域 |
| [HarnessKit 的项目判定](https://github.com/RealZST/HarnessKit/blob/1573269b3e572d3891db726ab53fcc6bba2384d7/website/src/content/docs/zh/docs/guides/scopes.mdx#L34-L44) | 文件夹本身未被认定为项目时，支持向下查找并勾选。Agent 配置或 MCP 文件也能作为识别依据 | 即使没有技能，只有 Agent 配置的目录也可能出现，适合综合工具 |
| [Skillshare 的工作区扫描](https://github.com/runkids/skillshare/blob/a90176c12fb75455addf145e95bd49c5f0f63ce2/website/docs/reference/commands/project.md#L76-L96) | 发现 Git 检出目录，包括以文件形式存在的 worktree 标记。找到后停止下钻，扫描为一次性操作 | plain 可以被登记，非 Git 的 notes 不会因技能自动列入。适合给一批仓库部署配置 |
| [Kitter 的扫描器](https://github.com/what1f/kitter/blob/8b23e594916c7fae1c8af8a7dd7c502633a12ff3/internal/core/adoption/scanner.go#L133-L216) · [遍历规则](https://github.com/what1f/kitter/blob/8b23e594916c7fae1c8af8a7dd7c502633a12ff3/internal/core/adoption/scanner.go#L306-L369) | 按指定根，或默认的主目录和已知项目，识别技能入口，按真实来源聚合引用 | 可从已有文件反查安装关系。扫描候选和注册项目是两个不同动作 |

### 对 My Skills 的建议

- **按照 Skill 发现，按照项目展示。** 例子中默认显示 shop、notes 两个项目。shop 下保留 api 子作用域。empty 可以手动添加，plain 无需出现，templates 仅作为未关联的技能库候选。
- **找到项目后继续找子作用域，找到技能包后停止向包内寻找项目。** 指定扫描和授权全盘扫描共用规则。快速扫描可限制深度，界面说明范围，并提供继续深扫。没有证据表明上面某一款已经完整覆盖所有授权卷、无 Git、嵌套仓库和增量发现。
- **首次进入就能浏览。** 自动收录只写管理器索引，单独列出待确认来源。明确执行安装、绑定或托管时才更改文件。丢失、未授权和确实删除分别显示。

## 3. 最值得拆开的三套工作流

### A. Skills Manager · 从技能库分发到项目，再把改动带回来

[中文功能说明](https://github.com/xingkongliang/skills-manager/blob/28c9f62effb865aeb22849f6d199db50769eb0c8/README.zh-CN.md#L70-L78) · [三种添加入口](https://github.com/xingkongliang/skills-manager/blob/28c9f62effb865aeb22849f6d199db50769eb0c8/src/components/AddProjectDialog.tsx#L16-L91) · [向项目分发](https://github.com/xingkongliang/skills-manager/blob/28c9f62effb865aeb22849f6d199db50769eb0c8/src-tauri/src/commands/projects.rs#L1242-L1362)

它把长期维护的技能库、全局工作区、项目工作区和自定义技能目录分开。添加项目有手工选取、扫描后勾选、关联现有目录三条路径。用户可以从库向项目分发，也可以将本地修改收回库里。预设是一组可重复应用的选择，应用后可看还缺哪些成员。

值得采用的是把「添加到项目」做成一次多选，清楚显示目标 Agent 和已存在项。给自建目录保留原地管理入口。预设可以先作为批量选择的快捷方式，后续再考虑自动跟随更新。

[项目移除检查](https://github.com/xingkongliang/skills-manager/blob/28c9f62effb865aeb22849f6d199db50769eb0c8/src-tauri/src/commands/projects.rs#L2101-L2155) 还会检查共享目录上的其他使用者和潜在的未保存内容。这类检查应同时用于拖拽、菜单、批量操作和撤销。

### B. Kitter · 先盘点散落的安装，再判断从哪里可用

[安装关系图示](https://github.com/what1f/kitter/blob/8b23e594916c7fae1c8af8a7dd7c502633a12ff3/assets/readme/skill-library.zh-CN.png) · [扫描预览](https://github.com/what1f/kitter/blob/8b23e594916c7fae1c8af8a7dd7c502633a12ff3/cmd/kitter/adopt.go#L23-L76) · [接管逻辑](https://github.com/what1f/kitter/blob/8b23e594916c7fae1c8af8a7dd7c502633a12ff3/internal/core/adoption/adopt.go#L53-L117) · [可用性计算](https://github.com/what1f/kitter/blob/8b23e594916c7fae1c8af8a7dd7c502633a12ff3/internal/core/effective/engine.go#L146-L246)

它将来源、引用、冲突、是否已纳管分别记录。扫描可预览，接管时会重新验证已知链接，特定链接可能被重指向。项目视图还会结合上层目录、个人目录与插件，按 Agent 估算可见项和上下文占用。

特别值得借鉴的是 [Agent 规则定义](https://github.com/what1f/kitter/blob/8b23e594916c7fae1c8af8a7dd7c502633a12ff3/docs/agent-plugins.md#L64-L80)。某个 Agent **会读取的多个位置**和**新安装推荐写入的位置**分开声明。兼容读取旧路径并不意味着还要把新技能装到旧路径。

My Skills 可以提供两个互相跳转的入口。点一个项目，看它自己保存了什么、此处预计能用什么。点一项 Skill，看真实源文件在哪里、哪些项目有副本、哪些引用会随源文件一起变化。首版先保证路径解释准确，上下文估算可延后。

### C. Skill Deck · 拖到多个项目时只写必要的文件

[复制流程](https://github.com/Hccake/skill-deck/blob/8055352ce6d55eb8310d81604bb591dc4a8cd60f/docs/skill-lifecycle.md#L204-L222) · [物理目录合并](https://github.com/Hccake/skill-deck/blob/8055352ce6d55eb8310d81604bb591dc4a8cd60f/docs/agent-model.md#L150-L156) · [统一处理同名版本](https://github.com/Hccake/skill-deck/blob/8055352ce6d55eb8310d81604bb591dc4a8cd60f/docs/adr/0011-centralize-scope-skill-version-election.md)

现有项目中直接安装的技能可复制到多个已添加项目。全局技能进入项目走安装流程。复制以本地完整包为准，固定源内容，并在写入前复核。若多个 Agent 解析到同一物理目录，界面保留全部名称，实际只写一次。

我们可以让这些流程共用拖拽手势，按目标给出不同默认值。以一个已将 Claude 目录链接到共享目录的项目为例，放手后反馈应具体到这种程度。

> 将 review 复制到 shop。Codex 和 Claude Code 共用一个目标目录，本次只新增 1 份副本。个人版保持不变。存在同名个人版，Claude Code 可能仍优先调用它。

再把同一项拖过去时，若内容一致直接提示已存在。若源和目标都有改动，提供比较、另存或保留，默认不覆盖。

## 4. 另外五个值得采用的细节

| 来源 | 有价值的做法 | 应用到 My Skills |
| --- | --- | --- |
| [HarnessKit 的范围切换](https://github.com/RealZST/HarnessKit/blob/1573269b3e572d3891db726ab53fcc6bba2384d7/website/src/content/docs/zh/docs/guides/scopes.mdx#L17-L44) | 全局、所有位置、单个项目之间切换。遗失项目保留状态，移除项目只清理列表 | 项目是筛选条件和拖放目标。移出列表与卸载技能用两条单独命令 |
| [Skillshare 的同步模式](https://github.com/runkids/skillshare/blob/a90176c12fb75455addf145e95bd49c5f0f63ce2/website/docs/understand/sync-modes.md#L11-L35) · [项目登记](https://github.com/runkids/skillshare/blob/a90176c12fb75455addf145e95bd49c5f0f63ce2/website/docs/reference/commands/project.md#L7-L49) | 分清逐项链接、逐项复制和整目录链接。登记可仅留本机，也可随配置共享 | 团队项目默认独立副本，个人多端可选单项链接。整目录共享要能识别，首版不必主动创建 |
| [Vercel Skills 的清单](https://github.com/vercel-labs/skills/blob/d39719a60cc463f507bec94c362b15b2bdd08a4e/docs/commands.md#L171-L225) | 对照项目锁文件区分已跟踪、本地修改、未跟踪与缺失，另外检查上游更新 | 优先只读兼容现有锁文件。无可靠基准时显示未知，避免按时间戳定胜负。不自动在用户仓库里新增文件 |
| [yibie 的验证方法](https://github.com/yibie/skills-manager/blob/38648a6ac708b5e2a3f8b117639fa97fb22096f9/docs/compatibility/project-bindings.md#L1-L29) | 为准确的客户端版本和目录组合保留真实调用验证结果，未运行单列 | 产品区分文件存在、规则推断和客户端已确认。兼容测试放在隔离测试项目，日常扫描不调用模型 |
| [DSH Skills Manager 的来源机制](https://github.com/MichengAI/dsh-skills-manager/blob/0910bc991849beff1b2a76d0bb29aa34f79b547d/README.md#L103-L130) · [路径表](https://github.com/MichengAI/dsh-skills-manager/blob/0910bc991849beff1b2a76d0bb29aa34f79b547d/README.md#L157-L193) | 社区插件可读第三方来源，开关控制 DSH 内调用，分类拖拽只改元数据，可自定义目录 | 允许添加未知 Agent 的只读根。拖到标签只改变分类，拖到项目才涉及文件。界面写明开关影响哪个客户端 |

**国内客户端要按具体产品核对。** [Skills Manager 的适配规则](https://github.com/xingkongliang/skills-manager/blob/28c9f62effb865aeb22849f6d199db50769eb0c8/src-tauri/src/core/tool_adapters.rs#L903-L976) 区分 WorkBuddy 与 WorkBuddy AI 的个人目录，也单独处理 DeepSeek Harness。DSH 插件还将项目下的 `.workbuddy/skills` 列为候选，而 [WorkBuddy 官方项目说明](https://www.workbuddy.cn/docs/workbuddy/From-Beginner-to-Expert-Guide/Function-Description/Project) 在代码开发场景里明确写了 `.codebuddy/skills`。管理器扫描某条路径，不足以证明原客户端会加载它。先支持发现，再按版本开放写入。

## 5. 用户反馈里值得提前处理的风险

以下 Issue 记录用户诉求或报告，未独立复现，不能据此断言当前版本仍存在问题。

- [Skills Manager #870](https://github.com/xingkongliang/skills-manager/issues/870) 有人想停用管理器，同时保留各个 Agent 里的真实文件。建议从首版就支持查看托管关系，允许将管理器创建的链接转成独立副本。
- [Skills Manager #873](https://github.com/xingkongliang/skills-manager/issues/873) 用户反馈已入库后仍遇到同名冲突。冲突对话框必须给出源和目标的实际路径、内容差异以及可选动作。
- [Kitter #37](https://github.com/what1f/kitter/issues/37) 用户希望把散落的本地内容复制进库集中维护。原地只读、跟随原件、创建独立副本都应保留选择。
- [Kitter #42](https://github.com/what1f/kitter/issues/42) 有过多选后仅拖动一项的反馈。开始拖动就显示选中数量，放手后列出新增、跳过和冲突数量。

## 6. 最终建议

**保留熟悉的能力。** 项目扫描、多 Agent 选择、双向复制、技能组合已有成熟参考。仅靠这些功能很难体现产品差异。

**首版把下面这条操作路径做完整。**

1. 用户授权一个父目录或全部可访问范围，自动得到项目清单、候选库和未扫描范围。任何一步都不要求先迁入中央库。
2. 点进项目，选择工作目录与 Agent，立即切换「项目自有」和「此处可用」。对每项显示来源与判定依据。
3. 多选后直接拖到全局、一个或多个项目。识别已有共享关系，分别列出将读到它的 Agent 数和将写入的真实目录数。
4. 只在发生冲突、覆盖、扩大共享范围或失去原件时要求额外确认。执行后能撤销，遇到外部修改则先比较。
5. 用户可随时停止管理。已有文件和第三方管理器关系保持原状，本工具创建的链接可以按需转换。

调研中确认了多种批量安装、分类拖拽和跨项目复制方式。没有充分证据证明某一款已把上述全部步骤连成一个双向拖放流程。这是值得用原型验证的机会，不能据此宣称市场上没有同类功能。
