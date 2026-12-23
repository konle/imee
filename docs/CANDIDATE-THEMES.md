# Imee 候选窗主题与外观交互系统

候选窗是用户接触最频繁的界面。本设计把“外观与交互”升级为四层共享 Token 的主题中心，Rune 设置页预览与原生 GDI 候选宿主消费同一份 `ResolvedTheme`，避免“设置里好看、实际候选不一样”。

## 四层结构

| 层 | 结构 | 内容 |
| --- | --- | --- |
| 配色 | `ThemePalette` | `bg`、`surface`、`highlight`、`accent`、`on_accent`、`text`、`secondary`、`muted`、`border`、`shadow` |
| 字体 | `ThemeTypography` | 拼音/候选/注释/品牌/序号字号，候选/拼音/注释字重；再叠加全局候选缩放 |
| 形状 | `ThemeShape` | 面板与单元格圆角、边框宽度、阴影强度、玻璃不透明度、分隔线 |
| 行为布局 | `ThemeSettings` | 横排/双行/竖排、舒适/紧凑、五种选中态、序号开关、品牌胶囊策略、注释排版、底部提示、分页指示 |

所有定义位于 `crates/imee-core/src/appearance.rs`，带 `schema_version=1` 和范围归一化。配色均以不透明 sRGB 存储；透明度属于形状 Token，统一作用于窗口，不让文字变透明。

## 15 套内置主题

通过 `pair` 成对调校，而不是机械反相：

| 组 | 浅色 | 深色 | 风格 |
| --- | --- | --- | --- |
| paper | 宣纸 Ink（暖白/朱砂） | 午夜 Midnight（灰蓝/琥珀） | Classic |
| jade | 青瓷 Jade（浅青/松石） | 松烟 Pine（墨绿/浅金） | Classic |
| mist | 晨雾 Mist（冷灰蓝/靛青） | 夜航 Night Blue（深海/冰青） | Classic |
| blush | 海棠 Begonia（奶油/豆沙珊瑚） | 暖夜 Amber Night（棕黑/奶油琥珀） | Classic |
| porcelain | 白瓷 Porcelain（近白极简） | 墨玉 Obsidian（近黑/印章红） | Classic |
| contrast | 高对比 Daylight（纯白黑字/亮黄选中） | — | 无障碍 |
| pixel | 像素 Pixel（直角硬边/亮黄高亮） | 像素夜 Pixel Night | Pixel |
| frosted | 柔光玻璃 Frosted | 夜雾玻璃 Night Glass | Glass |

- 旧版只保存 `palette` 的用户通过 `ThemeSettings::from_legacy_palette` 迁移为对应具体主题，不会被强制切到自动深色。
- 新用户默认开启自动深浅；选择具体主题卡片会明确关闭自动并保留该主题。
- 自动模式下按当前主题的 `pair` 找同组深/浅版本，例如 青瓷 ↔ 松烟、晨雾 ↔ 夜航、像素 ↔ 像素夜。

## 系统集成与降级

- **跟随 Windows 深浅**：读取 `HKCU\...\Themes\Personalize\AppsUseLightTheme`。
- **系统强调色**：读取 `HKCU\...\DWM\AccentColor`，只替换主题的 `accent` 与 `on_accent`；强调色上文字在近白/近黑中选择对比更高者，不破坏主题底色。
- **高对比**：读取 `HKCU\Control Panel\Accessibility\HighContrast\Flags`，或设置页“始终高对比”；解析为 `daylight_hc`。可选强制开关不依赖系统设置。
- **玻璃降级**：`ThemeStyle::Glass` 仅在不处于 RDP、未设置 `IMEE_REDUCE_EFFECTS`、未开启高对比时启用窗口半透明；否则 `backdrop_opacity` 归一为 `1.0`，保留柔光表面但完全实色，避免远程桌面和低对比视觉问题。
- 原生宿主通过 `SetLayeredWindowAttributes` 应用 `backdrop_opacity`，切到非玻璃主题时恢复完全不透明。

## 候选窗细化

### 布局与密度

- **横向单行 / 自动换行**：日常输入；长句候选自动占整行，其余候选围绕排布。
- **横向双行**：将本页候选按原始顺序均衡分到两行，适合高分辨率屏幕每页展示更多内容。
- **竖排列表**：每项独占一行，适合长注释、代码/终端与窄屏。
- **舒适 / 紧凑**：独立调整头部、行高、候选内边距与间距；全局缩放继续可用（80%–140%）。
- 布局保持 `CandidateInfo` 原始顺序，鼠标命中映射不因双行/竖排改变语义。

### 注释与基线

- `Below`：候选名与注释分成上下两带。只要当前页有任一注释且开启显示注释，整页统一预留注释行高度，无注释项也不会让文字基线上下跳。
- `Inline`：注释跟在候选词后同一行，适合短注释、辅助码；测量宽度时计入选中态与按钮。
- 关闭 `show_comments` 时不测量、不绘制、不预留注释行，窗口自然变矮。
- 注释使用 `secondary`（选中时 accent），主文字使用 `text`，弱化提示使用 `muted`。

### 五种选中态

不单靠颜色差异：

1. `Fill`：柔和圆角选中底 + 强调色序号与注释。
2. `Outline`：浅色选中底 + 强调色细边框 + 强调文字。
3. `LeftBar`：选中底 + 左侧强调色条。
4. `Underline`：选中底 + 主文字下强调线。
5. `Minimal`：无填充/边框，选中词与序号转为强调色并加重。

### 分页、品牌与提示

- `show_pagination`：`page_no` 为 0 基；上一页可用时左箭头为强调色，否则 muted；下一页依据 `is_last_page`。显示“第 N 页”；不改变候选点击区域。
- `brand`：总是 / 仅第一页 / 隐藏；隐藏或后续页时不测量、不绘制品牌胶囊，拼音区可使用剩余宽度。
- `show_hints`：可选的“↑↓ 选择 · 空格上屏 · Esc 取消”底部提示；可与分页共用 footer，也可分别关闭。
- `show_labels`：可隐藏序号，数字键选词仍按 Rime label 逻辑工作。
- header 仍以 accent 细条强调输入状态；字体、颜色、圆角、分隔线均来自主题 Token。

## 设置页主题中心

“外观与交互”页面：

- 3 列卡片画廊，每卡显示真实主题色板、名称、说明、浅/深/像素/玻璃标记与使用中状态；自定义主题单独成组。
- 自动深浅、跟随 Windows 强调色、始终高对比开关，并显示实时解析结果（具体主题、深浅、是否采用系统强调色、玻璃是否降级）。
- 布局、密度、选中态、序号、底部提示、分页、品牌策略、注释排版按钮即时保存并广播。
- 实时预览直接消费 `ResolvedTheme` 与真实所选字体文件，显示当前配色、字号/字重、圆角/边框、布局、密度、选中态、注释、品牌、提示与分页占位。窗口比例只是示意，实际几何以原生宿主按工作区测量为准，但 Token 来源一致。
- 原有候选缩放、注释开关、系统字体筛选、私有字体导入全部保留。

### 高级主题编辑器

- **创建自定义主题**：从当前解析结果复制，生成唯一 `custom-<pair>-N`，自动关闭自动深浅/系统强调色以免覆盖自定义配色。
- **颜色 Token**：10 个 `#rrggbb` 文本输入及色块；输入无效格式时保留旧值并显示具体颜色名，不写入破损主题。
- **形状与字体 Token**：圆角、边框、玻璃不透明度、候选/拼音/注释字号滑块。
- **实时可读性检查**：WCAG 对比度提示正文 <4.5:1、次要文字 <3:1、强调色过淡。
- **导入/导出**：`.imeetheme.json` 使用漂亮打印的 `ThemeSpec`；导入校验 `schema_version=1`、非空 id/name、背景与正文不能同色，自动重命名冲突，加入“我的主题”并应用。
- **移除/恢复默认**：移除自定义主题回到对应深浅内置主题；恢复默认外观重置为宣纸（自动深浅默认开启）。
- 所有滑块/编辑即时持久化并广播给候选宿主。

## 验证与人工验收

## 背景与质感（图片 / 壁纸 / 毛玻璃）

每套主题新增 `ThemeBackground` Token，随主题保存、导出和导入：

- `kind`：`solid` 主题纯色、`image` 本地图片、`wallpaper` 跟随当前 Windows 桌面壁纸、`acrylic` 系统毛玻璃/柔光透明。
- 图片：仅本地 PNG / JPG / JPEG / BMP；单文件 ≤12MB、单边 ≤8192、总像素 ≤4000 万；解码后按最长边 ≤4096 规范化成 PNG，按 SHA-256 截断命名存入 `<Imee home>/themes/backgrounds/bg-<hash>.png`。同一内容自动去重，不修改原始图片。
- 适配：`cover` 填充裁切、`contain` 完整居中、`tile` 平铺（超过窗口时等比缩小到可容纳）。
- 质感参数：图片贡献 `opacity` 0–100%、预渲染模糊 `blur` 0–24px、主题色蒙层 `tint` 0–95%、自定义蒙层颜色（高级 Tokens 暂用主题背景色）。
- 可读性保护 `auto_readability`：对**每一个合成后的背景像素**检查最差对比度，从配置蒙层强度起逐步提高，直到所有像素相对主题正文色达到 4.5:1、次要文字达到 3:1（高对比 7:1）。不是只看均值，因此多色/深条纹背景上的单个候选标签也不会落到低对比区域。文字、选中态、分页始终绘制在背景与蒙层之上，文字本身不透明。
- 高对比模式：强制实色，完全忽略图片/透明；RDP 或 `IMEE_REDUCE_EFFECTS=1`：关闭模糊与毛玻璃，回退实色；背景资源缺失/无法解码：回退主题纯色并显示警告。
- 内置玻璃主题 `Frosted / Frosted Night` 的 `background.kind=acrylic`。宿主优先尝试系统合成；当前 Windows 11 build 26300 的 GDI 窗口在启用 native accent 时出现内容不可见，因此**默认安全策略**为：若当前桌面壁纸可读，就用 `render_preview_acrylic` 的模糊/着色壁纸样本作为**不透明**背景（不加 layered，避免真实桌面内容与样本双曝）；仅当无壁纸/样本失败时，才使用受控 `WS_EX_LAYERED` alpha + 纯色主题底。高对比/RDP 仍回退实色。native accent 仅保留为显式诊断 opt-in，绝不默认启用。
- 为避免每次按键重复解码/模糊，GDI 宿主缓存按 `source path + modified + fit/opacity/blur/tint + theme colors + window size + scale` 计算 key 的已合成位图；缓存命中后仅做一次位图绘制。设置页预览在 `rune_poll` 中按同一 key 变更才重算，以 720×112/160/190 的布局近似尺寸生成，叠在候选内容下层。
- 编辑内置主题的背景会自动创建一个自定义主题副本，内置画廊不变；移除图片恢复纯色。背景图与 `ThemeStyle::Glass` 解耦：自定义玻璃主题也可显式选择纯色（此时不启用透明）。

### 主题包

`导出当前主题` 生成自包含的 `.imeetheme.json`：`format: imee-theme-package`、`version: 1`、`theme` 与 `assets`（背景图 PNG 的 base64）。导入同时兼容旧版纯 `ThemeSpec` JSON：

- 主题包：校验格式/版本、资源名、MIME、base64、大小与图片解码；重新规范化/哈希并写入本机受管目录再应用。
- 纯主题 JSON：若引用图片但本机没有对应资源，明确报错而不是静默丢掉背景；不含图片的主题照常导入。
- 导入冲突自动生成唯一 `custom-*` id；恶意路径如 `../evil.png` 不可能作为资源名（只接受单层安全文件名）。

### 背景实拍

- [Rune 设置页 · 本地图片背景预览](assets/candidate-themes/settings-background-preview.png)：可见“背景与质感”面板、托管文件名、适配/贡献/模糊/蒙层/可读性控制和实际合成在候选预览下层的渐变背景；分页左下、提示右下与真实候选一致。
- [原生候选 · 自定义图片 Cover](assets/candidate-themes/smoke-background-image-cover.png)：逐像素最差对比度蒙层后，深蓝条纹区域上的文字和标签仍清晰可读。
- [原生候选 · 当前桌面壁纸 Cover + 模糊](assets/candidate-themes/smoke-background-wallpaper-cover.png)。
- [原生候选 · 柔光玻璃（模糊壁纸样本，不透明、无双曝）](assets/candidate-themes/smoke-background-frosted.png)。
- [原生候选 · 减透明环境自动实色降级](assets/candidate-themes/smoke-background-frosted-reduced.png)。

### 已完成的视觉冒烟

- Rune 无窗口确定性快照（1280 宽）：[主题画廊与实时预览](assets/candidate-themes/settings-theme-center.png)。15 套主题色卡都带主题自身背景上的“1. 万象”样例，深色主题近白文字不再直接画在浅色卡片上而显得空白。
- Rune 自定义编辑态快照（1280 宽）：[高级主题编辑器](assets/candidate-themes/custom-editor.png)。可见已持久化的自定义主题、10 个颜色字段、实时预览（双行/紧凑/Outline 选中/Inline 注释/底部提示与分页）及圆角/边框/字号滑块。
- 原生 GDI 宿主实窗截图：
  - [宣纸 · 双行 · Outline · Inline 注释](assets/candidate-themes/smoke-ink-tworow.png)（384×186）
  - [像素夜 · 竖排 · LeftBar · 隐藏序号/品牌 · Below 注释 · 第 2 页](assets/candidate-themes/smoke-pixel-vertical.png)（146×416）
  - [柔光玻璃 · 紧凑 · Minimal · 操作提示](assets/candidate-themes/smoke-frosted-compact.png)（418×116）

自动化：

- `cargo test --offline -p imee-core appearance::tests`：15 套主题唯一性、正文/次要/强调文字对比度下限、自动配对、高对比覆盖、系统强调色、玻璃降级、导入校验、旧配置迁移。
- `cargo test --offline -p imee-gui`：主题卡片选择、自动开关、布局/选中/品牌/序号行为、自定义创建、颜色编辑与无效输入回滚、原有字体/缩放/注释测试。
- 原生宿主针对字体 Token、布局/密度、注释、分页、品牌与选中态进行测量/命中回归。

人工验收建议：

1. 打开外观页逐一点击浅色、深色、像素、玻璃主题，确认设置页卡片/预览与真实候选窗同步。
2. 分别测试横排、双行、竖排与紧凑模式，观察候选窗靠近屏幕边缘时仍翻转/限宽、鼠标点选正确。
3. 切换五种选中态、注释上下/同行、关闭注释、隐藏序号/品牌、开启底部提示与多页候选翻页。
4. 开启跟随系统深浅并切换 Windows 深浅；开启系统强调色验证只改变强调色，高对比模式核验可读性。
5. 创建自定义主题修改背景/强调色/圆角/字号，导出 JSON 后再导入；测试非法十六进制与非法主题文件不会破坏现有外观。
