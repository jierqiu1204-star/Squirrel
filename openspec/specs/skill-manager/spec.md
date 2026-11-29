# Squirrel 终端 Skill 管理器

## Purpose

Squirrel 是面向本机用户的 Rust 终端工具，启动命令为 `squ`。用户打开它就能盘点各 Agent 已安装的 Skill，从远程安装新 Skill，并自行勾选要更新的项。本文中的目录均为用户级目录，`~` 代表当前用户的主目录。

## Requirements

### Requirement: macOS 与 Linux 的命令行安装

Squirrel 必须（SHALL）允许用户通过 Homebrew 或 curl 安装适用于 macOS 和 Linux 的 x64、ARM64 预编译程序。私有 Release 使用具有仓库读取权限的 GitHub 凭据。

#### Scenario: 通过 Homebrew 安装

- **WHEN** 用户添加项目 tap 并安装 `squ`
- **THEN** Homebrew 校验对应架构的发布包，将 `squ` 加入其可执行文件目录，并可通过 `brew upgrade` 升级。

#### Scenario: 通过 curl 安装或升级

- **WHEN** 用户运行安装脚本
- **THEN** 脚本根据系统和架构下载发布包，核验 SHA-256 后将可执行文件原子替换到 `~/.local/bin/squ`，或 `SQUIRREL_INSTALL_DIR` 指定的目录。下载或校验失败时保留原有程序。

### Requirement: 原生 Windows 终端与安装

Squirrel 必须（SHALL）提供 Windows 10/11 x64 和 ARM64 的原生控制台程序。用户安装后可在 PowerShell 或 cmd 中输入 `squ`，进入与 macOS、Linux 相同的五项键盘菜单。

#### Scenario: 当前用户安装并运行

- **WHEN** 用户解压对应架构的 Windows 包并运行 `install.cmd`
- **THEN** 安装程序将 `squ.exe` 放入当前用户的本地应用目录，向用户 PATH 添加一条记录。重复运行可更新程序并保留已有 PATH 项。打开新的 PowerShell 或 cmd 即可执行 `squ`。用户也可以在解压目录直接执行 `.\squ.exe`。

#### Scenario: 使用 Windows 安装目录

- **WHEN** Windows 用户导入带空格或 Unicode 字符的原生路径，或运行 List、Update、Consolidate、Remove
- **THEN** 按当前 Windows 用户主目录发现及管理安装，保留 Git 来源中的正斜杠路径、同名冲突保护和操作失败时的回滚。创建符号链接遇到权限限制时，说明 Windows 所需权限并保留原件。后台寻源超时或取消时终止本次 Git 进程及其辅助进程。

### Requirement: 启动与主菜单

执行 `squ` 必须（SHALL）直接打开 Mole 风格的终端首页。宽屏左上显示绿色的 Squirrel ASCII 字标，右侧上下两行显示当前版本和一句产品说明。下方连续显示五行编号菜单，操作名称和说明各自左对齐，以青色和指针标出当前行。快捷键用竖线分隔，紧跟菜单，与终端底边的距离可随窗口高度变化。

所有内置终端文案必须（SHALL）使用英文，涵盖各级菜单、共享目录标签、计数、快捷键、搜索、确认、进度、结果、错误和命令帮助。用户提供的 Skill 名称、目录路径和远程链接保留原文。

#### Scenario: 从首页进入操作

- **WHEN** 用户不带参数运行 `squ`
- **THEN** 默认选中 List，依次显示下列五项。上下键或数字定位，Enter 进入，子页面 Esc 返回，首页 Q 退出。

```text
  ____              _                _
 / ___|  __ _ _   _(_)_ __ _ __ ___| |
 \___ \ / _' | | | | | '__| '__/ _ \ |
  ___) | (_| | |_| | | |  | | |  __/ |
 |____/ \__, |\__,_|_|_|  |_|  \___|_|   Squirrel v0.1.0
           |_|                           Manage skills for your local agents.

➤ 1. List         Find installed skills by agent
  2. Install      Import a local skill or install from a URL
  3. Update       Update selected skills or update all
  4. Consolidate  Move or copy skills to ~/.agents/skills/
  5. Remove       Remove selected skill installations

↑↓ / 1–5 Select  |  Enter Open  |  Q Quit
```

#### Scenario: 调整终端大小

- **WHEN** 终端缩小，无法将完整字标、版本和产品说明并排放下，或高度不足以同时容纳字标和五项操作
- **THEN** 使用紧凑的文字标题，优先保留菜单和选中项。快捷键按完整操作换行，放宽窗口后恢复并排布局。

### Requirement: 按实际安装目录统计

List、Update、Consolidate、Remove 的目录视图必须（SHALL）共用一份分组清单。List 直接打开目录视图，后三项在多选页按 Tab 打开。共享目录 `~/.agents/skills/` 置顶，其后只列本机有配置目录或安装记录的 Agent。Consolidate 仅列私有来源目录。Update 统计已确认可更新的条目，其余视图统计安装数。每行显示数量条、组名和右对齐的个数。

#### Scenario: 共享项只在其实际安装位置计数

- **GIVEN** 共享目录有 4 个 Skill，Codex 私有目录有 2 个，Claude Code 私有目录有 1 个，OpenCode 已配置且私有目录为空
- **WHEN** 用户打开 List，或在 Remove 中按 Tab
- **THEN** 分组如下。即使某个 Agent 能读取共享目录，其私有数量也只反映该目录自己的条目。

```text
List
Select an installation directory.

➤ 1. ████████  Shared  ~/.agents/skills                      4 skills
  2. ████      Codex  ~/.codex/skills                        2 skills
  3. ██        Claude Code  ~/.claude/skills                  1 skill
  4.           OpenCode  ~/.config/opencode/skills           0 skills

↑↓  |  Enter Open  |  / Search  |  R Refresh  |  Esc Back
```

#### Scenario: 空目录、其他 Agent 与符号链接

- **WHEN** Squirrel 读取本地清单
- **THEN** 缺少共享目录时仍显示共享行和 0 个。其他已识别的 Agent 按实际路径列出，已配置但没有 Skill 的显示 0 个。
- **AND** 每个含 `SKILL.md` 的 Skill 目录或指向它的有效符号链接计一项。不同目录里的同名安装各自在所属目录计数，失效链接不计入已安装数。OpenCode 用户目录根层的单文件 Skill（如 `review.md`）也计一项。[OpenCode 的 Skill 发现规则](https://opencode.ai/docs/skills/#discovery)

### Requirement: List 浏览、搜索与修改来源

List 必须（SHALL）支持逐目录浏览、用 `/` 按名称搜索、用 `CO`（Change Origin，依次输入 C、O）为所选 Skill 设置远程来源或标记为本地。

#### Scenario: 查看目录内的 Skill

- **WHEN** 用户在分组清单选中一个目录并按 Enter
- **THEN** 页首显示实际目录路径，每行左侧显示 Skill 名称，右侧显示已跟踪的远程链接、`System skill`、`Local skill` 或 `No tracked origin`。

#### Scenario: 工具随附的 Skill

- **WHEN** 安装位于 Codex 的 `.system` 目录、与其中的清单名称及内容完全匹配，或是本机 Skillbox 登记且清单声明 Skillbox 的 `capture-skill`、`import-skill` 辅助项
- **THEN** 在列表显示“System skill”，详情显示提供方。移入共享目录的已识别副本沿用该标签，启动和手动重试均跳过其自动寻源。用户用 `CO` 明确设置的来源或本地标记优先显示。
- **AND** List 可浏览 Codex 的系统原件。批量更新、归集和移除保持系统原件由 Codex 管理。

#### Scenario: 将 Skill 标记为本地

- **WHEN** 用户按 `CO` 并提交 `local`，或在来源待确认的 Skill 详情按 `L Mark as local`
- **THEN** 立即显示 `Local skill`，清除该安装的来源跟踪记录，停止搜索和检查更新，忽略迟到的结果。修改清单、重新启动或按 `R` 后均沿用标记。Consolidate 移动或复制时保留标记。
- **AND** 用户按 `L Unmark local` 可清除标记，由程序重新判断来源。用 `CO` 成功绑定远程后，链接取代本地标记。

#### Scenario: 搜索已安装的 Skill

- **WHEN** 用户按 `/` 并输入部分名称
- **THEN** 在分组页搜索全部已安装 Skill，结果保留所属目录。在目录内搜索只筛选当前目录。搜索忽略大小写，Esc 退出搜索并回到原列表。

#### Scenario: 手动关联或纠正来源

- **WHEN** 用户选中一个 Skill，输入 `CO`，提交可定位到一个 Skill 的 GitHub 或 Gitee 链接
- **THEN** 立即显示并保存新来源，下次启动和检查更新时继续使用。变更来源本身只修改跟踪记录。
- **AND** 用户取消或链接无法解析为 Skill 时，原来的来源和本地文件均保留。

### Requirement: 自动寻找已有 Skill 的远程来源

首次启动及以后发现安装时，Squirrel 必须（SHALL）先检查已有跟踪记录、系统提供方、用户的本地标记和可用的本机安装凭据。仅对来源待确认的 Skill 在后台自动查询 GitHub。手动输入的 GitHub 和 Gitee 来源均可继续用于安装和更新。

#### Scenario: 从本机安装记录识别远程来源

- **WHEN** 共享目录的安装锁文件记录了该 Skill 的仓库和子路径，或该 Skill 的清单受 Git 跟踪且存在于本机缓存的 origin 分支
- **THEN** 直接采用该来源。Git 仓库旁边未受跟踪的文件，以及只在本地新提交的 Skill，继续按来源待确认处理。本地导入记录本身不能确认作者。
- **AND** 锁文件只提供 GitHub 仓库，或安装已搬离锁文件对应的目录时，该仓库可作为线索，必须核对清单才可绑定。

#### Scenario: 通过托管的 GitSkills 快照发现候选

- **WHEN** 已配置索引发布地址，且安装仍缺少来源
- **THEN** 按本地清单的 Git blob 哈希前缀拉取所需的压缩分片，按完整哈希在本地检索。索引请求不发送清单内容、完整哈希或 GitHub token。
- **AND** 同一哈希优先核验 Star 数较高的不同仓库，仍须通过 GitHub 树或 Git 核对精确清单和路径唯一性。索引无响应、无候选或候选未通过时继续原来的搜索。

#### Scenario: 查找首次遇到的独立仓库或合集

- **WHEN** 本地安装缺少明确来源
- **THEN** 从该安装的清单链接、本机安装记录和已跟踪的合集取得候选。同时用声明名称和不同的安装目录名（单文件用文件名去掉扩展名）搜索 GitHub 的仓库名称、描述、README 和提交消息。README 检索优先查 `agent-skills` 主题，同时覆盖未标主题的仓库。有 GitHub token 时也搜索 `SKILL.md` 的内容和路径。搜索使用名称，清单原文保留在本机。
- **AND** 同名独立仓库、名称不同的合集及其中任意层级的 Skill 均使用相同流程。实现不得内置特定 Skill 名称到仓库地址的映射或默认合集名单。

#### Scenario: 声明名与安装名不同

- **WHEN** 本地安装目录或单文件名与清单声明的名称不同
- **THEN** 两种名称各自并行查询 GitHub，各自可先核对一个候选。两路结果与本机线索一起参与排序。忽略 ASCII 大小写后相同的名称只查一次。
- **AND** 两个名称共享五个索引候选名额。两路返回的同一个仓库只占一个名额，每个不同的名称均有机会核对自己的候选。

#### Scenario: GitHub 确认同源

- **WHEN** 本机线索或 GitHub 索引给出的候选仓库中，当前版本有唯一 Skill 清单与本地内容完全一致，或能从历史版本确认唯一的现有 Skill 路径
- **THEN** 在本轮已验证的候选中选择 GitHub stars 最多的仓库，保存其跟踪分支和 Skill 路径。自动关联只写来源记录。
- **AND** 同一仓库内先比较当前版本。多个路径有相同的当前清单，或只能匹配多个历史路径时，该仓库无法单独确认来源。

#### Scenario: 转载合集先返回结果

- **GIVEN** 两个仓库在不同子目录提供同一份清单，另一个 star 数更高的仓库仅提到了该 Skill
- **WHEN** 首次定位合集或手动重新比较来源时，较低 star 的候选先匹配
- **THEN** 在查找时限内继续比较候选。只有能用当前或历史清单确认唯一有效路径的仓库参与最终排序，选择其中 star 数最高者。
- **AND** 优先使用搜索结果的 star 数，缺失时读取仓库元数据。已知计数（含零）优先于未知计数。同星或全部未知时按仓库全名排序。

#### Scenario: 重新比较已经保存的 GitHub 来源

- **WHEN** 用户在普通 Skill 的 GitHub 来源详情按 `R Recheck origin`
- **THEN** 将当前来源加入候选，同时核对其他搜索结果。确认当前来源及排名更优的匹配时更换记录。比较未完成或未发现更优匹配时保留原记录及更新基准。
- **AND** 普通刷新尊重手动来源、安装凭据及旧版缺少来源标记的记录。`CO` 指定的来源优先于仍在执行的搜索。

#### Scenario: 使用本机已有的代理

- **WHEN** 查找来源期间访问 GitHub API 或 Git 仓库
- **THEN** 发现 `HTTPS_PROXY` 或 `ALL_PROXY` 中已配置的代理。没有环境代理时，Windows 可使用当前用户启用的静态代理并遵循它的绕过规则。`NO_PROXY` 匹配目标时使用直连。
- **AND** 按主机分别记住 API 和 Git 最近成功的连接方式。连接或 TLS 失败、传输停滞且存在另一条允许的路径时，可在剩余查找时间内切换一次。认证和限流响应按原响应处理。取消或超过查找时限时结束请求。
- **AND** 请求接受压缩响应，解压后的内容沿用响应大小上限，响应过大或未完整返回时不得视为未命中。

#### Scenario: GitHub API 限流或本地安装属于旧版本

- **WHEN** GitHub API 返回 403，或候选仓库当前的清单与本地版本不同
- **THEN** 树接口不可用时，可对已取得地址的候选仓库浅层获取跟踪分支的当前树。需要比对旧版本时再检查提交历史。历史匹配绑定到分支上的现有 Skill，供 Update 检查新版本。任一路限流、失败或超时时，采用已验证候选中排名最优的一项。
- **AND** 若 Git 记录了清单原样移动，移动前的历史版本也可用于确认当前子目录。

#### Scenario: 合集里的安装

- **WHEN** 候选仓库有多个 Skill，且仓库名、清单所在目录和本地安装名可以各不相同
- **THEN** 核对仓库树并记录匹配的实际子目录和分支。代码索引返回的文件摘要和路径可用于优先核对候选。确认来源时仍须核对分支中的精确清单和路径唯一性。仓库名、目录名及提交消息仅供发现候选。

#### Scenario: 确认一项后识别同合集的其他安装

- **GIVEN** GitHub 自动寻源已确认某一安装属于包含多个 Skill 的仓库
- **WHEN** 保存该安装的来源，或在详情按 `R` 后再次确认同一来源
- **THEN** 用该分支的清单内容一次核对所有来源待确认的本地安装。唯一匹配的项直接绑定到各自的子目录，包括改名的副本、排队和执行中的项，以及此前未命中或超时的项。
- **AND** 派发下一个任务前先跳过已匹配的排队项，取消对应的在途请求，清除旧查找结果，忽略迟到的结果。其余项继续独立查找。同一会话内新发现的安装可直接复用已确认的合集。
- **AND** 已标为自动选择的来源若与新合集均能再次验证，可按同一排序规则更新到更优来源。
- **AND** 若仍有安装的清单未出现在当前树中，同一合集及分支共享一次有 30 秒时限的后台历史核对。旧版清单只有能唯一对应到仍然存在的 Skill 路径时才可绑定。
- **AND** 写入前重新检查安装的来源状态、实际路径和清单内容。同一清单在合集内对应多个路径时，该合集无法确认来源。

#### Scenario: 没有匹配

- **WHEN** 本机线索和索引候选均未能确认来源
- **THEN** 结束本轮查找，显示 `No tracked origin`。每项最多核对 3 个本机线索和 5 个索引候选。只有用户主动标记才将该项归为 `Local skill`。

#### Scenario: 查找中断或用户已指定来源

- **WHEN** 一个 Skill 自工作线程开始处理起经过 30 秒仍未确认来源，或查找遇到错误且其余查找均未确认来源
- **THEN** 结束搜索状态，详情显示未完成的原因。超时后终止本次查找的网络请求和 Git 子进程。后台结果返回时，沿用用户已保存的来源。
- **AND** 记住本次未命中或未完成的结果。普通刷新和重新启动时沿用结果，清单变更或从旧查找策略升级时重新检查。在 Skill 详情按 `R` 重试该项，其他列表按 `R` 可重试来源待确认的项。已有远程来源、系统 Skill 和标记为本地的项均跳过。

#### Scenario: 查看来源查找进度

- **WHEN** 用户停留在首页或 List，后台正在查找来源或核对合集历史
- **THEN** 各终端使用纯文字显示进度，例如 `3/15 checked | 2 found`。未命中和超时只计入已检查数。
- **AND** 搜索进展会自动更新计数。窄窗口缩短文案，保留快捷键。来源查找与合集历史核对全部结束后收起计数行。
- **AND** 匿名时同时处理最多两个安装，配置 GitHub token 时最多三个。等待中的项显示排队状态，轮到它时获得完整的 30 秒。经过 15 秒且任一名称已取得索引候选时，将剩余时间用于核对仓库和历史。合集历史按实际开始时间独立计时。

### Requirement: Install 本地导入与远程安装

Install 必须（SHALL）先给出“Import local skill”和“Install from URL”两项。本地导入总是移动到共享目录。远程安装根据 `~/.claude/` 目录是否存在决定目标。

#### Scenario: 本地导入

- **WHEN** 用户选择“Import local skill”并指定一个有效的本地 Skill
- **THEN** 将整个 Skill 移至 `~/.agents/skills/<skill>/`，随附的脚本和资源一并移动。成功后源位置消失，共享数量刷新，已有来源或本地标记随安装保留，仍待确认的项进入自动查找流程。

#### Scenario: 输入 GitHub 链接且本机有 Claude Code

- **WHEN** 用户选择“Install from URL”，提交 GitHub 链接，且 `~/.claude/` 目录存在
- **THEN** 列出且只列出 `~/.agents/skills/` 和 `~/.claude/skills/` 两个目标。用户选择后安装到对应目录并记录来源。即使 `~/.claude/skills/` 尚未创建也提供该选项。

#### Scenario: 输入链接且本机没有 Claude Code

- **WHEN** 用户提交远程链接，且 `~/.claude/` 目录不存在
- **THEN** 直接使用 `~/.agents/skills/`，按需创建目录，安装后保存来源并刷新列表。

#### Scenario: 链接指向含多个 Skill 的仓库

- **WHEN** 链接指向仓库根目录且其中有多个有效 Skill
- **THEN** 让用户选一个，记录具体子路径。指向单个 Skill 的链接直接使用该 Skill。无有效 Skill 时说明原因并保留已有安装。

#### Scenario: 查看远程 Skill 读取进度

- **WHEN** 用户提交远程链接，界面显示 `Reading remote skills…`
- **THEN** 标题下方显示单行字符进度条。等候仓库目录时进度条往返滑动，取得目录后按实际读完的 Skill 数量填充，例如 `[####--------] 2/6`。
- **AND** 读取结束或失败时收起进度条。按 Esc 立即返回，已取消请求的进度不会出现在下一次读取中。

### Requirement: 跨目录多选

Update、Consolidate、Remove 必须（SHALL）直接打开跨目录的 Skill 多选页。初始全部未选。标题旁实时显示全局已选数及可选数，例如 `2/7 selected`。↑↓ 移动光标，Space 切换当前安装的 `○` / `●`，Enter 提交全部已选项，Q 取消本次操作。进入或退出筛选、切换目录时按安装路径保留勾选。右侧显示可辨别安装位置的路径。所有操作使用英文文案。

#### Scenario: 筛选或切换目录后提交

- **WHEN** 用户勾选共享目录的一项，用 `/` 搜索或 Tab 查看另一目录，再勾选一项
- **THEN** 两项都计入标题总数。按 Enter 包含两项，即使其中一项在当前视图不可见。再次按 Space 取消该行勾选。空选提交提示先按 Space，Q 退出后再次进入从零勾选开始。

### Requirement: Update 选择更新和一键全部更新

打开 Update 必须（SHALL）检查已跟踪的来源，在多选列表中逐渐列出已确认可更新的 Skill。目录视图显示各目录的可更新个数。检查依据是所跟踪 Skill 的内容变化。同仓库其他子目录的提交不触发该 Skill 的更新。

#### Scenario: 统计可更新项

- **WHEN** 某个目录装有 4 个 Skill，其中 2 个上游已变更、1 个已是最新、1 个未跟踪远程
- **THEN** 此目录显示 2 个，进入后仅列出这 2 个待更新项。上游暂不可达时标出尚未完成的检查，数量只包含已确认的更新。
- **AND** 首次关联来源或用 `CO` 改绑后，将本地内容与新来源比较，相同则计 0，不同则可供勾选。成功安装或更新后，以该次的上游内容作为后续检查的基准。

#### Scenario: 只应用用户所选更新

- **WHEN** 用户进入目录，用空格勾选一项或多项并按 Enter
- **THEN** 只更新勾选项，在原安装位置写入并刷新数量。若多个入口指向同一份文件，只更新该实体一次。独立安装的同名副本保持各自的版本。
- **AND** 仅浏览或取消选择时保留本地内容。单项更新失败时保留其原安装和原版本记录。

#### Scenario: 一键更新所有目录

- **WHEN** 用户在 Update 的多选页或目录视图按一次 `A`
- **THEN** 等待当前所有已跟踪安装的检查完成，自动更新全部已确认可更新的实体，无需再次按键。范围是所有目录，与当前目录、筛选词或已勾选项无关。等待期间按 Esc 可以取消。
- **AND** 同一实体的多个入口只更新一次。检查或下载失败的项在结果中标出，其他可更新项继续。没有更新时显示英文提示。

### Requirement: Consolidate 归集与文件冲突

执行 Consolidate 时，Squirrel 必须（SHALL）只归集勾选的私有安装。列表为 Claude Code 标示 Copy，为其他 Agent 标示 Move，并列出来源路径。Enter 将选中项复制或移动到 `~/.agents/skills/`，保留 Claude 原件、远程来源和未选中的安装入口。单文件 Skill 进入共享目录时采用 `<skill>/SKILL.md` 形式。

#### Scenario: 同一次整理中既有移动又有复制

- **GIVEN** `~/.codex/skills/review/` 和 `~/.claude/skills/pdf/` 各有一个 Skill，共享目录为空
- **WHEN** 用户在 Consolidate 中勾选这两项并按 Enter
- **THEN** 共享目录出现 `review/` 和 `pdf/`，Codex 原目录中的 `review/` 移除，Claude 原目录中的 `pdf/` 保留。共享、Codex、Claude Code 的数量分别为 2、0、1。再次执行得到相同结果。

#### Scenario: 目标已存在或文件操作失败

- **WHEN** Install 或 Consolidate 的目标位置已有同名 Skill
- **THEN** 同一实际目录视为已就位。Consolidate 遇到内容相同、已知来源无冲突的副本时，复用共享项并保留已有来源。此时移除非 Claude 的旧条目，保留 Claude 原件。内容不同或已知来源冲突时，保留双方并显示冲突路径。
- **AND** Install 遇到不同安装占用目标时保留双方并提示。移动要在目标完整可用后才移除源项。读写失败时保留原件和既有目标，清理本次写入的残缺副本，按实际位置刷新数量。

#### Scenario: 整理符号链接

- **WHEN** 待整理的非 Claude 条目是指向其他位置的符号链接
- **THEN** 已指向共享项时仅移除旧链接。若目标在外部目录，将 Skill 内容归集成功后仅移除旧链接，保留外部原件。Claude Code 侧保留的入口在整理后仍应可用。

### Requirement: Remove 按安装位置删除

Remove 必须（SHALL）按安装路径支持跨目录勾选。第一次 Enter 显示所有待删路径以及指向所选实体的其他安装链接，第二次 Enter 才提交。Esc 回到列表并保留勾选，Q 放弃整批。若确认时路径已失效或改指其他实体，保留整批安装并提示重新核对。提交出错时回滚本次删除。

#### Scenario: 删除一份独立安装

- **WHEN** 用户在列表中勾选其中一份安装并按 Enter
- **THEN** 显示待删除的实际路径。确认后移除该条目及其跟踪记录并刷新数量，其他目录里的独立副本及其来源保留。取消时保留原状。

#### Scenario: 删除链接或共享实体

- **WHEN** 用户选择符号链接或共享目录里的真实 Skill
- **THEN** 删除链接时只移除该链接，保留它所指向的文件和来源。删除共享实体时，在确认前标明共享路径和已发现的引用，确认后仅删除选中路径。
