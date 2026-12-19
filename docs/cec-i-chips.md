# CEC-I 主板芯片对照表

本表按原版 **64 KiB CEC-I** 的[主板顶视图][layout]和[表 4-1][parts]排列，U1 至 U45 各占一行。型号取自手册，未逐片核对实机丝印。CEC-IA、CEC-2000 和外接卡另有位号，不能直接套用。

点击「附图」中的数字可打开原理图。同一颗芯片的不同门可能分画在多张图上。例如 U18 的一半处理磁带输入，另一半在彩色电路里。[附图 7][d7] 只有插座和电源滤波，没有新增的 U 位号。信号名末尾的 `*` 表示低电平有效。

| 位号 | 型号 | 器件 | 在主板上的用途 | 附图 |
| --- | --- | --- | --- | --- |
| U1 | 6502 | 8 位 CPU | 执行程序，输出 16 位地址和读写信号，通过 D0–D7 传送数据。 | [1][d1] |
| U2 | 74LS244 | 八路三态缓冲器 | 驱动地址总线低 8 位 A0–A7，DMA 时可释放总线。 | [1][d1] |
| U3 | 74LS244 | 八路三态缓冲器 | 驱动地址总线高 8 位 A8–A15，与 U2 同步使能。 | [1][d1] |
| U4 | MMU 4006 | 存储器管理芯片 | 管理存储体和软开关，分时送出 DRAM 行列地址，产生 RAM、ROM、键盘及 I/O 片选。 | [1][d1] |
| U5 | HM50464 | 64K × 4 位 DRAM | 保存主存每个字节的低四位 MD0–MD3。 | [1][d1] |
| U6 | HM50464 | 64K × 4 位 DRAM | 保存主存每个字节的高四位 MD4–MD7，与 U5 组成 64 KiB 主存。 | [1][d1] |
| U7 | 27256 | 32 KiB EPROM | 存放 BASIC、Monitor 等系统程序，另一半供 LOGO 等扩展程序使用。 | [1][d1] |
| U8 | 74LS00 | 四个二输入与非门 | 合并 ROM 片选，参与存储体译码和 U17 的 RAM 时序控制，另一路反相视频亮度信号。 | [1][d1]、[2][d2]、[4][d4] |
| U9 | 74LS04 | 六路反相器 | 反相存储体选择和写选通信号，形成 `C0BX*`、`256EN2*`，并参与 U24 使能控制。 | [1][d1]、[3][d3] |
| U10 | 74LS02 | 四个二输入或非门 | 组合地址和读写条件，控制 U7 片选及 `$C0Bx` 写入选通。 | [1][d1] |
| U11 | 74LS08 | 四个二输入与门 | 译码辅助 ROM 窗口，合并 `RAMEN*` 与 `AURAMEN*`，产生 DRAM 列选允许信号 `CASEN*`。 | [1][d1] |
| U12 | 74LS374 | 八位三态 D 触发器 | 每次视频取数时锁存 MD0–MD7，送到 VID0–VID7，供字符和图形电路使用。 | [2][d2] |
| U13 | 2732 | 4 KiB EPROM | 前 2 KiB 存西文字模，后 2 KiB 将图形数据转换为待显示的点阵。 | [2][d2] |
| U14 | 74LS166 | 八位并入串出寄存器 | 并行装入 U13 的点阵，逐点移出 `SEROUT*`，送往视频合成电路。 | [2][d2] |
| U15 | IOU 4007 | 输入输出管理芯片 | 管理显示软开关、扫描地址和同步信号，处理键盘状态、扬声器和磁带输出。 | [2][d2] |
| U16 | 74S109 | 双 JK 触发器 | 将约 14.318 MHz 主振时钟分频，得到约 7.159 MHz 和 3.58 MHz。 | [2][d2] |
| U17 | PAL 4008 | 可编程阵列逻辑 | 生成 CPU 时钟、Q3、DRAM 行列选通和视频移位时序。`80VID*` 输入上拉，固定为 40 列时序。 | [2][d2] |
| U18 | MC1458 | 双运算放大器 | 一路对磁带读入信号作过零检测，另一路缓冲 U30 的色差平衡参考电压。 | [3][d3]、[4][d4] |
| U19 | NE558 | 四路定时器 | 由 `$C07x` 同时触发，将四路游戏杆电阻值转换成不同宽度的脉冲。 | [3][d3] |
| U20 | 74LS251 | 三态八选一选择器 | 读 `$C060–$C067` 时按 A0–A2 选择磁带输入、三个按钮或四路定时状态，送到 MD7。 | [3][d3] |
| U21 | 74LS138 | 三线至八线译码器 | 按 256 字节分区，产生 `C0XX*` 和 1–7 号槽的 ROM 片选 `IOSEL1*–IOSEL7*`。 | [3][d3] |
| U22 | 74LS138 | 三线至八线译码器 | 细分板载 I/O 地址，用 `$C06x` 选通 U20，用 `$C07x` 触发 U19。 | [3][d3] |
| U23 | 74LS138 | 三线至八线译码器 | 将 `$C090–$C0FF` 按每槽 16 字节分开，产生 `DEV1*–DEV7*`。 | [3][d3] |
| U24 | 74LS245 | 八位双向总线收发器 | 在 CPU 和外设的 D0–D7 与存储器侧的 MD0–MD7 之间传送数据，也能隔离两侧。 | [3][d3] |
| U25 | KB3600 | 键盘扫描编码器 | 扫描键盘矩阵和修饰键，向 U26 送出键码，向 U15 报告按键状态 AKD 和选通 KSTRB。 | [3][d3] |
| U26 | 2716 | 2 KiB EPROM | 结合 U25 键码与 Caps Lock 查表，输出七位字符码。A10 接地，只用到 1 KiB。 | [3][d3] |
| U27 | 74LS164 | 八位串入并出寄存器 | 按 14 MHz 移入串行像素，Q3–Q6 给 U28 取色，Q7 提供延迟后的亮度信号。 | [4][d4] |
| U28 | 74LS175 | 四位 D 触发器 | 按 3.58 MHz 锁存四位取样，送电阻网络形成色差信号。 | [4][d4] |
| U29 | 74LS74 | 双 D 触发器 | 一路配合黑白开关控制 3.58 MHz 陷波电路，另一路产生 PAL 色度逐行倒相信号。 | [4][d4] |
| U30 | TCA650 | 色度调制器 | 把 R−Y 和 B−Y 调制到 4.43 MHz PAL 副载波，输出色度，再由外围电路叠加亮度和同步。 | [4][d4] |
| U31 | 74LS139 | 双二线至四线译码器 | 译码辅助地址区，在 `$4000–$7FFF` 字库窗口按 A0 选择 U33 或 U34。 | [5][d5] |
| U32 | 74LS174 | 六位 D 触发器 | 写 `$C0B0` 时锁存控制字。D0–D3 选字库分组，D4 控制彩色，D5 切换 U35 和 U7。 | [5][d5] |
| U33 | CECWL I | 128 KiB 字库 ROM | 偶地址读出 16 × 16 汉字每行左半边的 8 个点。 | [5][d5] |
| U34 | CECWL II | 128 KiB 字库 ROM | 奇地址读出 16 × 16 汉字每行右半边的 8 个点。 | [5][d5] |
| U35 | 27256 | 32 KiB EPROM | 存放汉字处理程序、码表，以及映射到 `$C300` 的中文入口和 `$C600` 的软盘引导程序。 | [5][d5] |
| U36 | 74LS02 | 四个二输入或非门 | 让 DMA 请求控制 CPU 时钟和地址缓冲，参与 U24 收发门控，并反相色同步选通信号。 | [1][d1]、[3][d3]、[4][d4] |
| U37 | 74LS125 | 四路三态缓冲器 | 控制读写信号，隔离视频取数周期，缓冲 14 MHz 主时钟，并由 U32 控制彩色允许线 CLREN。 | [1][d1]、[2][d2]、[5][d5] |
| U38 | 74LS10 | 三个三输入与非门 | 合并 U35 的选通条件，产生 `$C800–$CFFF` 扩展 ROM 选通 `IOSTROB*`，并控制 U24 使能。 | [1][d1]、[3][d3] |
| U39 | 74LS323 | 八位双向移位寄存器 | 在 CPU 并行字节与磁盘串行位流之间转换，也用于读取写保护状态。 | [6][d6] |
| U40 | 256 × 8 PROM | 256 字节定序 ROM | 按当前状态、读写模式与输入查表，控制 U39 移位和 U42 的下一状态。 | [6][d6] |
| U41 | 74LS259 | 八位可寻址锁存器 | 响应 `$C0E0–$C0EF`，控制四相步进、电机、驱动器选择及 Q6、Q7 读写模式。 | [6][d6] |
| U42 | 74LS174 | 六位 D 触发器 | 保存 U40 给出的状态，同步磁盘读入脉冲 RDDATA，产生写入信号 WRDATA。 | [6][d6] |
| U43 | 74LS132 | 四个施密特与非门 | 整形软驱控制信号，配合 U41 和 U45 产生驱动器使能 `ENBL1` 等信号。 | [6][d6] |
| U44 | 74LS05 | 六路开集电极反相器 | 反相并驱动软驱写请求 WRREQ 等控制线，给 U45 提供电机定时触发信号。 | [6][d6] |
| U45 | 555 | 单稳态定时器 | 与 R73、C56 配合，在撤销电机请求后延迟约 1 秒再停转。 | [6][d6] |

## 核对原理图时容易混淆的地方

- **U17 与 80 列**　[时钟电路说明][clock]写明，原版主板把 U17 第 9 脚 `80VID*` 经电阻上拉到 +5 V。[附图 2][d2] 中是 R9（1 kΩ）。这解释了写 `$C00D` 后能从 `$C01F` 读到置位，屏幕仍保持 40 列的现象。U17 的 PAL 指可编程阵列逻辑，电视制式的 PAL 色度由 U30 产生。
- **U32 与消色**　[汉字处理电路][bank]说明 D4 为 0 时禁止彩色。`POKE 49328,0` 还会把字库分组和 ROM 选择一并清零。D5 只切换辅助空间 `$8000–$BFFF` 的来源，0 选 U35，1 选 U7。
- **U35 的型号**　[附图 5][d5] 印成 `25276`。[主板顶视图][layout]、[表 4-1][parts]和[硬件手册的 ROM 说明][rom]都标为 `27256`，本表据此采用后者。
- **U35 与 U40**　6502 执行的 [BOOT0][boot] 在 U35 片内偏移 `$4600–$46FF`。U40 存放软驱读写控制逻辑，原图只注明容量和组织方式，具体料号待核实。
- **型号与用途**　[存储器章节][ram]将 U5、U6 细分为 HM50464P-15（150 ns）。表 4-1 对 U20、U30 的器件名称与本机接法有出入，表中用途按[输入选择电路][io]和[彩色调制电路][video]填写。

## 用 ROM 存档核对实机丝印

[MAME 的 CEC-I 清单][mame]中有七个位号的镜像。文件名提供了查找实物型号的线索，尤其是 U40 的 `M2822`。不同批次可能用不同的 ROM，核对时请分别记录原理图型号、芯片丝印和镜像校验值。

| 存档文件 | 位号 | 每片容量 | 内容 |
| --- | --- | --- | --- |
| `u7.tmm24256ap.bin` | U7 | 32 KiB | 1.1 系统程序 |
| `u13.9433c-0202.rcl-zh-32.bin` | U13 | 4 KiB | 字符和图形转换表 |
| `u26.9433c-0201.rcl-zh-16.bin` | U26 | 2 KiB | 键盘转换表 |
| `u33.mx231024-0059.bin` | U33 | 128 KiB | 字模左半 |
| `u34.mx231024-0060.bin` | U34 | 128 KiB | 字模右半 |
| `u35.tmm24256ap.bin` | U35 | 32 KiB | 1.1 中文系统及引导程序 |
| `u40.m2822.bin` | U40 | 256 字节 | 软驱定序表 |

1.21 的 U7、U35 分别名为 `u7.alt`、`u35.alt`。自检版另有 `u7.selftest.bin`。模拟器使用前六片 [ROM](../README.md#firmware)，软驱由[控制器代码](../crates/recec-core/src/disk.rs)模拟。

[mame]: https://github.com/mamedev/mame/blob/4e1ced5d6aa4dcc1eea859798a4f3fca63396b0c/src/mame/apple/apple2e.cpp#L6480-L6507
[parts]: https://github.com/wixette/cec-i-docs/blob/main/docs/02-system-principles-maintenance/ch04a1-motherboard-part1a.md#L13-L34
[layout]: https://github.com/wixette/cec-i-docs/blob/main/docs/02-system-principles-maintenance/images/fig-4-1.png
[clock]: https://github.com/wixette/cec-i-docs/blob/main/docs/02-system-principles-maintenance/ch04a2-motherboard-part1b.md#L59-L60
[bank]: https://github.com/wixette/cec-i-docs/blob/main/docs/02-system-principles-maintenance/ch04b-motherboard-part2.md#L579
[rom]: https://github.com/wixette/cec-i-docs/blob/main/docs/04-hardware-reference/ch03a-motherboard-cpu-memory-io.md#L461-L471
[ram]: https://github.com/wixette/cec-i-docs/blob/main/docs/04-hardware-reference/ch03a-motherboard-cpu-memory-io.md#L388-L398
[boot]: https://github.com/wixette/cec-i-docs/blob/main/docs/04-hardware-reference/ch03c-interfaces-asic.md#L348
[io]: https://github.com/wixette/cec-i-docs/blob/main/docs/04-hardware-reference/ch03c-interfaces-asic.md
[video]: https://github.com/wixette/cec-i-docs/blob/main/docs/04-hardware-reference/ch03b-display-circuits.md#L711-L729
[d1]: https://github.com/wixette/cec-i-docs/blob/main/docs/04-hardware-reference/images/fig-hw-app-d-01.png
[d2]: https://github.com/wixette/cec-i-docs/blob/main/docs/04-hardware-reference/images/fig-hw-app-d-02.png
[d3]: https://github.com/wixette/cec-i-docs/blob/main/docs/04-hardware-reference/images/fig-hw-app-d-03.png
[d4]: https://github.com/wixette/cec-i-docs/blob/main/docs/04-hardware-reference/images/fig-hw-app-d-04.png
[d5]: https://github.com/wixette/cec-i-docs/blob/main/docs/04-hardware-reference/images/fig-hw-app-d-05.png
[d6]: https://github.com/wixette/cec-i-docs/blob/main/docs/04-hardware-reference/images/fig-hw-app-d-06.png
[d7]: https://github.com/wixette/cec-i-docs/blob/main/docs/04-hardware-reference/images/fig-hw-app-d-07.png
