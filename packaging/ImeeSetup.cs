// Imee personal input method graphical installer.
// Compiled by scripts/build-release.ps1 with the compressed payload embedded as
// the managed resource "ImeePayload.zip". The production manifest requests
// administrator approval so COM/TSF registration and Program Files writes work.

using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Drawing;
using System.Drawing.Drawing2D;
using System.IO;
using System.IO.Compression;
using System.Reflection;
using System.Runtime.InteropServices;
using System.Security.Principal;
using System.Text;
using System.Text.RegularExpressions;
using System.Threading;
using System.Threading.Tasks;
using System.Windows.Forms;
using Microsoft.Win32;

namespace ImeeSetup
{
    internal static class Theme
    {
        public static readonly Color Paper = Color.FromArgb(247, 243, 236);
        public static readonly Color PaperDeep = Color.FromArgb(241, 233, 222);
        public static readonly Color Ink = Color.FromArgb(45, 39, 33);
        public static readonly Color Muted = Color.FromArgb(125, 112, 98);
        public static readonly Color Accent = Color.FromArgb(181, 84, 45);
        public static readonly Color AccentDark = Color.FromArgb(145, 63, 32);
        public static readonly Color AccentHover = Color.FromArgb(164, 72, 37);
        public static readonly Color AccentPress = Color.FromArgb(131, 55, 28);
        public static readonly Color Gold = Color.FromArgb(233, 180, 111);
        public static readonly Color Pale = Color.FromArgb(250, 234, 220);
        public static readonly Color Line = Color.FromArgb(225, 213, 197);
        public static readonly Color White = Color.FromArgb(255, 253, 249);
        public static readonly Color Success = Color.FromArgb(51, 126, 93);
        public static readonly Color Danger = Color.FromArgb(174, 62, 51);
        public static readonly Color LogBg = Color.FromArgb(250, 247, 241);
    }

    internal static class Drawing
    {
        public static GraphicsPath RoundRect(RectangleF r, float radius)
        {
            float d = radius * 2f;
            if (d > r.Width) d = r.Width;
            if (d > r.Height) d = r.Height;
            GraphicsPath p = new GraphicsPath();
            if (d <= 0.1f) { p.AddRectangle(r); return p; }
            p.AddArc(r.X, r.Y, d, d, 180, 90);
            p.AddArc(r.Right - d, r.Y, d, d, 270, 90);
            p.AddArc(r.Right - d, r.Bottom - d, d, d, 0, 90);
            p.AddArc(r.X, r.Bottom - d, d, d, 90, 90);
            p.CloseFigure();
            return p;
        }
    }

    internal class RoundedPanel : Panel
    {
        public int Radius = 16;
        public Color FillColor = Theme.White;
        public Color BorderColor = Theme.Line;
        public float BorderWidth = 1f;

        public RoundedPanel()
        {
            SetStyle(ControlStyles.UserPaint | ControlStyles.AllPaintingInWmPaint |
                     ControlStyles.OptimizedDoubleBuffer | ControlStyles.ResizeRedraw |
                     ControlStyles.SupportsTransparentBackColor, true);
            BackColor = Theme.Paper;
        }

        protected override void OnPaint(PaintEventArgs e)
        {
            Graphics g = e.Graphics;
            g.Clear(BackColor);
            g.SmoothingMode = SmoothingMode.AntiAlias;
            RectangleF r = new RectangleF(0.5f, 0.5f, Width - 1f, Height - 1f);
            using (GraphicsPath path = Drawing.RoundRect(r, Radius))
            using (SolidBrush b = new SolidBrush(FillColor))
            {
                g.FillPath(b, path);
                if (BorderWidth > 0f && BorderColor.A > 0)
                {
                    using (Pen pen = new Pen(BorderColor, BorderWidth)) g.DrawPath(pen, path);
                }
            }
        }
    }

    internal class RoundedButton : Button
    {
        public int Radius = 12;
        public Color FillColor = Theme.Accent;
        public Color HoverColor = Theme.AccentHover;
        public Color PressColor = Theme.AccentPress;
        public Color BorderColor = Color.Transparent;
        public bool Secondary = false;
        private bool hover;
        private bool down;

        public RoundedButton()
        {
            SetStyle(ControlStyles.UserPaint | ControlStyles.AllPaintingInWmPaint |
                     ControlStyles.OptimizedDoubleBuffer | ControlStyles.ResizeRedraw |
                     ControlStyles.SupportsTransparentBackColor, true);
            FlatStyle = FlatStyle.Flat;
            FlatAppearance.BorderSize = 0;
            BackColor = Theme.Paper;
            ForeColor = Color.White;
            Font = new Font("Microsoft YaHei UI", 10.2f, FontStyle.Bold);
            Cursor = Cursors.Hand;
            TabStop = true;
        }

        public void MakeSecondary()
        {
            Secondary = true;
            FillColor = Theme.White;
            HoverColor = Color.FromArgb(253, 246, 238);
            PressColor = Theme.PaperDeep;
            BorderColor = Theme.Line;
            ForeColor = Theme.Ink;
        }

        public void MakeAccent()
        {
            Secondary = false;
            FillColor = Theme.Accent;
            HoverColor = Theme.AccentHover;
            PressColor = Theme.AccentPress;
            BorderColor = Color.Transparent;
            ForeColor = Color.White;
        }

        protected override void OnMouseEnter(EventArgs e) { hover = true; Invalidate(); base.OnMouseEnter(e); }
        protected override void OnMouseLeave(EventArgs e) { hover = false; down = false; Invalidate(); base.OnMouseLeave(e); }
        protected override void OnMouseDown(MouseEventArgs e) { if (e.Button == MouseButtons.Left) { down = true; Invalidate(); } base.OnMouseDown(e); }
        protected override void OnMouseUp(MouseEventArgs e) { down = false; Invalidate(); base.OnMouseUp(e); }
        protected override void OnEnabledChanged(EventArgs e) { Invalidate(); base.OnEnabledChanged(e); }

        protected override void OnPaint(PaintEventArgs e)
        {
            Graphics g = e.Graphics;
            g.Clear(BackColor);
            g.SmoothingMode = SmoothingMode.AntiAlias;
            Color fill = down ? PressColor : (hover ? HoverColor : FillColor);
            if (!Enabled) fill = Secondary ? Color.FromArgb(244, 239, 232) : Color.FromArgb(202, 177, 161);
            RectangleF r = new RectangleF(0.5f, 0.5f, Width - 1f, Height - 1f);
            using (GraphicsPath path = Drawing.RoundRect(r, Radius))
            using (SolidBrush b = new SolidBrush(fill))
            {
                g.FillPath(b, path);
                if (Secondary && BorderColor.A > 0)
                {
                    using (Pen pen = new Pen(BorderColor, 1f)) g.DrawPath(pen, path);
                }
            }
            Color tc = Enabled ? ForeColor : (Secondary ? Theme.Muted : Color.FromArgb(255, 245, 236));
            TextRenderer.DrawText(g, Text, Font, ClientRectangle, tc,
                TextFormatFlags.HorizontalCenter | TextFormatFlags.VerticalCenter |
                TextFormatFlags.SingleLine | TextFormatFlags.NoPrefix | TextFormatFlags.NoPadding);
        }
    }

    internal class BadgePanel : RoundedPanel
    {
        protected override void OnPaint(PaintEventArgs e)
        {
            base.OnPaint(e);
            Graphics g = e.Graphics;
            g.SmoothingMode = SmoothingMode.AntiAlias;
            using (Pen p = new Pen(Theme.Accent, 4.4f))
            {
                p.StartCap = LineCap.Round;
                p.EndCap = LineCap.Round;
                p.LineJoin = LineJoin.Round;
                g.DrawLines(p, new PointF[] { new PointF(21f, 39f), new PointF(32f, 50f), new PointF(55f, 27f) });
            }
        }
    }

    internal class HeroPanel : Panel
    {
        public HeroPanel()
        {
            SetStyle(ControlStyles.UserPaint | ControlStyles.AllPaintingInWmPaint |
                     ControlStyles.OptimizedDoubleBuffer | ControlStyles.ResizeRedraw, true);
            BackColor = Theme.Ink;
            Dock = DockStyle.Top;
            Height = 152;
        }

        protected override void OnPaint(PaintEventArgs e)
        {
            Graphics g = e.Graphics;
            g.SmoothingMode = SmoothingMode.AntiAlias;
            using (LinearGradientBrush bg = new LinearGradientBrush(new Rectangle(0, 0, Width + 1, Height + 1),
                       Color.FromArgb(43, 36, 31), Color.FromArgb(68, 51, 41), LinearGradientMode.Horizontal))
            {
                g.FillRectangle(bg, ClientRectangle);
            }
            // Quiet decorative arcs on the right.
            using (Pen ring = new Pen(Color.FromArgb(30, 233, 180, 111), 1.5f))
            {
                g.DrawEllipse(ring, Width - 250, -125, 330, 330);
                g.DrawEllipse(ring, Width - 195, -70, 220, 220);
            }
            // Imee signature: five ascending/descending warm bars.
            int[] heights = { 13, 22, 31, 21, 11 };
            for (int i = 0; i < heights.Length; i++)
            {
                RectangleF bar = new RectangleF(48 + i * 9, 91 - heights[i], 5.2f, heights[i]);
                using (GraphicsPath p = Drawing.RoundRect(bar, 2.4f))
                using (SolidBrush b = new SolidBrush(i == 2 ? Theme.Gold : Theme.Accent))
                {
                    g.FillPath(b, p);
                }
            }
            using (Font title = new Font("Microsoft YaHei UI", 27f, FontStyle.Bold))
            using (Font sub = new Font("Microsoft YaHei UI", 10.6f))
            using (Font badge = new Font("Segoe UI", 8.6f, FontStyle.Bold))
            {
                TextRenderer.DrawText(g, "Imee", title, new Rectangle(112, 36, 330, 54), Color.FromArgb(255, 249, 240),
                    TextFormatFlags.NoPadding | TextFormatFlags.SingleLine | TextFormatFlags.NoPrefix);
                TextRenderer.DrawText(g, "基于 librime 的个人自用输入法", sub, new Rectangle(114, 91, 560, 28), Color.FromArgb(235, 218, 192),
                    TextFormatFlags.NoPadding | TextFormatFlags.SingleLine | TextFormatFlags.NoPrefix);
                Rectangle pill = new Rectangle(Width - 264, 35, 220, 30);
                using (GraphicsPath p = Drawing.RoundRect(pill, 15))
                using (SolidBrush b = new SolidBrush(Color.FromArgb(36, 233, 180, 111)))
                {
                    g.FillPath(b, p);
                }
                TextRenderer.DrawText(g, "WINDOWS x64  ·  v0.14.2", badge, pill, Theme.Gold,
                    TextFormatFlags.HorizontalCenter | TextFormatFlags.VerticalCenter | TextFormatFlags.SingleLine | TextFormatFlags.NoPadding);
            }
            using (LinearGradientBrush line = new LinearGradientBrush(new Rectangle(0, Height - 3, Width + 1, 3),
                       Theme.Accent, Theme.Gold, LinearGradientMode.Horizontal))
            {
                g.FillRectangle(line, 0, Height - 3, Width, 3);
            }
        }
    }

    internal class ImeeProgress : Control
    {
        private int _value;
        public int Value
        {
            get { return _value; }
            set { int v = Math.Max(0, Math.Min(100, value)); if (v != _value) { _value = v; Invalidate(); } }
        }

        public ImeeProgress()
        {
            SetStyle(ControlStyles.UserPaint | ControlStyles.AllPaintingInWmPaint |
                     ControlStyles.OptimizedDoubleBuffer | ControlStyles.ResizeRedraw, true);
            BackColor = Theme.Paper;
            Height = 12;
        }

        protected override void OnPaint(PaintEventArgs e)
        {
            Graphics g = e.Graphics;
            g.SmoothingMode = SmoothingMode.AntiAlias;
            RectangleF track = new RectangleF(0, 0, Width, Height);
            using (GraphicsPath path = Drawing.RoundRect(track, Height / 2f))
            {
                using (SolidBrush bg = new SolidBrush(Color.FromArgb(236, 226, 212))) g.FillPath(bg, path);
                if (_value > 0)
                {
                    g.SetClip(path);
                    float w = Math.Max(Height, Width * _value / 100f);
                    using (LinearGradientBrush fill = new LinearGradientBrush(new RectangleF(0, 0, Math.Max(Width, 1), Height),
                               Theme.Accent, Theme.Gold, LinearGradientMode.Horizontal))
                    {
                        g.FillRectangle(fill, 0, 0, w, Height);
                    }
                    g.ResetClip();
                }
            }
        }
    }

    internal class InstallConfig
    {
        public string InstallDir;
        public string WanxiangDir;
        public bool Autostart;
        public bool DesktopShortcut;
        public bool WanxiangNeedsInstall;
    }

    internal class InstallOutcome
    {
        public bool Success;
        public string Error;
        public string InstallDir;
        public string WanxiangDir;
        public bool Autostart;
        public bool Registered;
        public bool AddedToList;
        public bool EngineStarted;
        public bool Preview;
        public bool WanxiangNeedsInstall;
    }

    internal class CliResult
    {
        public int ExitCode;
        public bool TimedOut;
        public string StdOut;
        public string StdErr;
        public string All { get { return (StdOut + "\n" + StdErr).Trim(); } }
    }

    public class InstallerForm : Form
    {
        private const string PayloadResource = "ImeePayload.zip";
        // Loaded TSF DLLs are image-locked in Explorer, QQ and other hosts and
        // cannot be overwritten safely during an in-place upgrade. `imee-cli`
        // derives the System32/SysWOW64 filenames from its own build version
        // (`imee_tsf_<version>.dll`, `imee_tsf_<version>_x86.dll`); the payload's
        // x86 file is already named for that version. The installer therefore
        // extracts the payload unchanged and hands the unversioned imee_tsf.dll
        // to `register-tsf`; it must never hardcode a release version here.
        private readonly bool isAdmin;
        private readonly bool previewMode;
        private readonly bool previewDone;
        private Panel pageSelect, pageProgress, pageDone;
        private TextBox txtInstall, txtWanxiang, txtLog;
        private Label lblWanxiangTitle, lblWanxiangHint, lblSelectError, lblProgressTitle, lblProgressSub, lblStage, lblPercent, lblDoneSummary, lblStatus1, lblStatus2, lblStatus3, lblDoneNote;
        private string configuredWanxiang, legacyWanxiang;
        private bool configuredWanxiangInvalid;
        private ImeeProgress progress;
        private RoundedButton btnInstall, btnExit, btnBack, btnRetry, btnLaunch, btnOpenDir, btnCloseDone;
        private volatile bool working;
        private InstallOutcome lastOutcome;

        public InstallerForm(string[] args)
        {
            isAdmin = IsAdministrator();
            previewMode = HasArg(args, "--preview-demo");
            previewDone = HasArg(args, "--preview-done");
#if DEV_PREVIEW
            isAdmin = true;
#else
            // The production executable embeds a requireAdministrator manifest.
            // Keep the explicit check for unusual host/token configurations.
#endif
            Text = "Imee 输入法 · 安装程序";
            ClientSize = new Size(820, 700);
            FormBorderStyle = FormBorderStyle.FixedSingle;
            MaximizeBox = false;
            StartPosition = FormStartPosition.CenterScreen;
            BackColor = Theme.Paper;
            Font = new Font("Microsoft YaHei UI", 9.5f);
            // The manifests intentionally use system DPI virtualization, like
            // classic Win32 installers. Geometry and GDI text therefore scale
            // together on 125%/150%/200% desktops instead of only fonts scaling.
            AutoScaleMode = AutoScaleMode.None;
            DoubleBuffered = true;
            Icon = null;
            try { Icon = Icon.ExtractAssociatedIcon(Application.ExecutablePath); } catch { }
            Controls.Add(new HeroPanel());
            BuildSelectPage();
            BuildProgressPage();
            BuildDonePage();
            ShowPage(pageSelect);
            FormClosing += OnFormClosing;
            Shown += delegate
            {
                if (previewDone)
                {
#if DEV_PREVIEW
                    ShowOutcome(new InstallOutcome { Success = true, InstallDir = @"C:\Program Files\Imee", WanxiangDir = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.ApplicationData), "Rime"), Autostart = true, Registered = true, AddedToList = true, EngineStarted = true, Preview = true });
#endif
                }
            };
        }

        private static bool HasArg(string[] args, string flag)
        {
            foreach (string a in args) if (a == flag) return true;
            return false;
        }

        private static bool IsAdministrator()
        {
            try
            {
                using (WindowsIdentity identity = WindowsIdentity.GetCurrent())
                {
                    WindowsPrincipal principal = new WindowsPrincipal(identity);
                    return principal.IsInRole(WindowsBuiltInRole.Administrator);
                }
            }
            catch { return false; }
        }

        /// <summary>Prefer the existing Imee directory so re-running Setup upgrades in place.</summary>
        private static string DetectExistingInstallDir()
        {
            try
            {
                using (RegistryKey key = Registry.LocalMachine.OpenSubKey(@"SOFTWARE\Imee"))
                {
                    string dir = key == null ? null : key.GetValue("InstallDir") as string;
                    if (!String.IsNullOrEmpty(dir) && Directory.Exists(dir) && File.Exists(Path.Combine(dir, "imee-cli.exe")))
                        return dir.TrimEnd('\\');
                }
            }
            catch { }
            try
            {
                using (RegistryKey key = Registry.LocalMachine.OpenSubKey(@"SOFTWARE\Classes\CLSID\{8E4B1F3A-2D76-4C9B-A7E1-5F0C3D8B6A21}\InprocServer32"))
                {
                    string dll = key == null ? null : key.GetValue("") as string;
                    if (!String.IsNullOrEmpty(dll))
                    {
                        string dir = Path.GetDirectoryName(dll);
                        if (!String.IsNullOrEmpty(dir) && Directory.Exists(dir) && File.Exists(Path.Combine(dir, "imee-cli.exe")))
                            return dir.TrimEnd('\\');
                    }
                }
            }
            catch { }
            return null;
        }

        private static bool HasExistingInstallation(string directory)
        {
            if (String.IsNullOrEmpty(directory)) return false;
            try
            {
                return File.Exists(Path.Combine(directory, "imee.exe"))
                    || File.Exists(Path.Combine(directory, "imee-engine.exe"))
                    || File.Exists(Path.Combine(directory, "imee-cli.exe"))
                    || File.Exists(Path.Combine(directory, "imee-tray.exe"));
            }
            catch { return false; }
        }

        private static string ExistingInstallVersion(string directory)
        {
            try
            {
                string gui = Path.Combine(directory, "imee.exe");
                if (File.Exists(gui))
                {
                    string version = FileVersionInfo.GetVersionInfo(gui).FileVersion;
                    if (!String.IsNullOrEmpty(version)) return version;
                }
            }
            catch { }
            return "旧版本";
        }

        /// <summary>
        /// Read the existing per-user Imee configuration before falling back to
        /// legacy Rime defaults. This is deliberately a tiny JSON string-field
        /// reader (System.Web.Extensions is not guaranteed in the installer
        /// compiler), with full JSON escape decoding for Windows paths.
        /// </summary>
        private static string ReadExistingImeeWanxiang()
        {
            try
            {
                string home = Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData);
                if (String.IsNullOrEmpty(home)) return null;
                string settings = Path.Combine(Path.Combine(home, "Imee"), "settings.json");
                if (!File.Exists(settings)) return null;
                string value = ReadJsonStringField(File.ReadAllText(settings, Encoding.UTF8), "wanxiang_path");
                if (String.IsNullOrWhiteSpace(value)) return null;
                return Environment.ExpandEnvironmentVariables(value.Trim());
            }
            catch { return null; }
        }

        private static string ReadJsonStringField(string json, string key)
        {
            if (json == null) return null;
            string token = "\"" + key + "\"";
            int search = 0;
            while (true)
            {
                int at = json.IndexOf(token, search, StringComparison.Ordinal);
                if (at < 0) return null;
                int i = at + token.Length;
                while (i < json.Length && Char.IsWhiteSpace(json[i])) i++;
                if (i >= json.Length || json[i] != ':') { search = i; continue; }
                i++;
                while (i < json.Length && Char.IsWhiteSpace(json[i])) i++;
                if (i >= json.Length || json[i] == 'n') return null;
                if (json[i] != '"') return null;
                i++;
                StringBuilder value = new StringBuilder();
                while (i < json.Length)
                {
                    char c = json[i++];
                    if (c == '"') return value.ToString();
                    if (c != '\\') { value.Append(c); continue; }
                    if (i >= json.Length) return null;
                    char esc = json[i++];
                    switch (esc)
                    {
                        case '"': value.Append('"'); break;
                        case '\\': value.Append('\\'); break;
                        case '/': value.Append('/'); break;
                        case 'b': value.Append('\b'); break;
                        case 'f': value.Append('\f'); break;
                        case 'n': value.Append('\n'); break;
                        case 'r': value.Append('\r'); break;
                        case 't': value.Append('\t'); break;
                        case 'u':
                            if (i + 4 > json.Length) return null;
                            value.Append((char)Convert.ToInt32(json.Substring(i, 4), 16));
                            i += 4;
                            break;
                        default: return null;
                    }
                }
                return null;
            }
        }

        private static bool SameDirectory(string a, string b)
        {
            if (String.IsNullOrWhiteSpace(a) || String.IsNullOrWhiteSpace(b)) return false;
            return String.Equals(a.Trim().TrimEnd('\\', '/'), b.Trim().TrimEnd('\\', '/'), StringComparison.OrdinalIgnoreCase);
        }

        private Label MakeLabel(Control parent, string text, float size, FontStyle style, Color color, int x, int y, int w, int h)
        {
            Label l = new Label();
            l.Text = text;
            l.Font = new Font("Microsoft YaHei UI", size, style);
            l.ForeColor = color;
            l.BackColor = Color.Transparent;
            l.AutoSize = false;
            l.UseMnemonic = false;
            l.Bounds = new Rectangle(x, y, w, h);
            l.Margin = Padding.Empty;
            parent.Controls.Add(l);
            return l;
        }

        private RoundedButton MakeButton(Control parent, string text, int x, int y, int w, int h, bool primary)
        {
            RoundedButton b = new RoundedButton();
            b.Text = text;
            b.Bounds = new Rectangle(x, y, w, h);
            if (!primary) b.MakeSecondary();
            parent.Controls.Add(b);
            return b;
        }

        private TextBox MakeTextBox(Control parent, int x, int y, int w, int h)
        {
            TextBox t = new TextBox();
            t.BorderStyle = BorderStyle.FixedSingle;
            t.Font = new Font("Microsoft YaHei UI", 10f);
            t.ForeColor = Theme.Ink;
            t.BackColor = Color.White;
            t.Bounds = new Rectangle(x, y, w, h);
            t.AutoSize = false;
            parent.Controls.Add(t);
            return t;
        }

        private void BuildSelectPage()
        {
            pageSelect = new Panel();
            pageSelect.BackColor = Theme.Paper;
            pageSelect.Bounds = new Rectangle(0, 152, 820, 548);
            Controls.Add(pageSelect);

            MakeLabel(pageSelect, "01  /  安装位置", 9.4f, FontStyle.Bold, Theme.Accent, 44, 18, 500, 23);
            MakeLabel(pageSelect, "选择位置，然后交给 Imee。", 22f, FontStyle.Bold, Theme.Ink, 42, 40, 730, 46);
            MakeLabel(pageSelect, "全新安装无需预先准备词库：这里只保存推荐的词库安装位置，完成安装后在 Imee 设置中下载官方最新版。", 9.2f, FontStyle.Regular, Theme.Muted, 44, 91, 732, 28);

            RoundedPanel card1 = new RoundedPanel();
            card1.Bounds = new Rectangle(44, 132, 732, 94);
            card1.Radius = 15;
            pageSelect.Controls.Add(card1);
            MakeLabel(card1, "安装目录", 9.3f, FontStyle.Bold, Theme.Ink, 20, 11, 420, 23);
            MakeLabel(card1, "程序与运行时，默认在 Program Files", 8.4f, FontStyle.Regular, Theme.Muted, 400, 12, 312, 22).TextAlign = ContentAlignment.TopRight;
            txtInstall = MakeTextBox(card1, 20, 40, 578, 34);
            string existingInstall = DetectExistingInstallDir();
            txtInstall.Text = existingInstall ?? Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.ProgramFiles), "Imee");
            RoundedButton b1 = MakeButton(card1, "浏览…", 612, 39, 100, 36, false);
            b1.Font = new Font("Microsoft YaHei UI", 9.5f, FontStyle.Bold);
            b1.Radius = 10;
            b1.Click += delegate { BrowseFolder(txtInstall, "选择 Imee 的安装目录", txtInstall.Text); };

            RoundedPanel card2 = new RoundedPanel();
            card2.Bounds = new Rectangle(44, 238, 732, 112);
            card2.Radius = 15;
            pageSelect.Controls.Add(card2);
            lblWanxiangTitle = MakeLabel(card2, "万象词库目录  ·  手动指定", 9.3f, FontStyle.Bold, Theme.Ink, 20, 11, 600, 23);
            txtWanxiang = MakeTextBox(card2, 20, 40, 578, 34);
            txtWanxiang.TextChanged += delegate { UpdateWanxiangHint(); if (lblSelectError != null) lblSelectError.Text = ""; };
            RoundedButton b2 = MakeButton(card2, "浏览…", 612, 39, 100, 36, false);
            b2.Font = new Font("Microsoft YaHei UI", 9.5f, FontStyle.Bold);
            b2.Radius = 10;
            b2.Click += delegate { BrowseFolder(txtWanxiang, "选择万象词库所在的 Rime 目录", txtWanxiang.Text); };
            lblWanxiangHint = MakeLabel(card2, "", 8.5f, FontStyle.Regular, Theme.Muted, 20, 82, 692, 22);
            // Upgrade precedence: existing Imee configuration (including a
            // custom managed official-lexicon directory) beats legacy defaults.
            configuredWanxiang = ReadExistingImeeWanxiang();
            if (!String.IsNullOrEmpty(configuredWanxiang))
            {
                txtWanxiang.Text = configuredWanxiang;
                configuredWanxiangInvalid = !IsWanxiangDirectory(configuredWanxiang);
            }
            else
            {
                legacyWanxiang = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.ApplicationData), "Rime");
                if (IsWanxiangDirectory(legacyWanxiang)) txtWanxiang.Text = legacyWanxiang;
                else
                {
                    // Fresh machine: recommend a writable managed location.
                    // Nothing needs to exist there yet; downloading happens
                    // later from the existing Wanxiang library page.
                    txtWanxiang.Text = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), "Imee", "wanxiang");
                }
            }
            UpdateWanxiangHint();

            CheckBox chkAuto = new CheckBox();
            chkAuto.Text = "登录 Windows 后自动启动 Rime 引擎";
            chkAuto.Font = new Font("Microsoft YaHei UI", 9.4f);
            chkAuto.ForeColor = Theme.Ink;
            chkAuto.BackColor = Color.Transparent;
            chkAuto.AutoSize = true;
            chkAuto.Checked = true;
            chkAuto.Location = new Point(46, 367);
            chkAuto.UseMnemonic = false;
            pageSelect.Controls.Add(chkAuto);

            CheckBox chkLink = new CheckBox();
            chkLink.Text = "创建桌面快捷方式（打开 Imee 设置）";
            chkLink.Font = new Font("Microsoft YaHei UI", 9.4f);
            chkLink.ForeColor = Theme.Ink;
            chkLink.BackColor = Color.Transparent;
            chkLink.AutoSize = true;
            chkLink.Checked = true;
            chkLink.Location = new Point(395, 367);
            chkLink.UseMnemonic = false;
            pageSelect.Controls.Add(chkLink);

            RoundedPanel tip = new RoundedPanel();
            tip.Bounds = new Rectangle(44, 410, 732, 63);
            tip.Radius = 14;
            tip.FillColor = Color.FromArgb(249, 235, 222);
            tip.BorderColor = Color.FromArgb(240, 220, 199);
            pageSelect.Controls.Add(tip);
            MakeLabel(tip, "安装后加入 Windows 输入法列表，不改默认输入法。", 9.5f, FontStyle.Bold, Theme.Ink, 18, 10, 690, 23);
            MakeLabel(tip, "按 Win + Space 切换到 Imee；在 Imee 内按 Ctrl + ` 打开状态菜单。原小狼毫与词库不受影响。", 8.8f, FontStyle.Regular, Theme.Muted, 18, 34, 698, 22);

            lblSelectError = MakeLabel(pageSelect, "", 9.1f, FontStyle.Regular, Theme.Danger, 44, 475, 442, 50);
            lblSelectError.BackColor = Theme.Paper;
            btnExit = MakeButton(pageSelect, "退出", 504, 484, 92, 44, false);
            btnExit.Click += delegate { Close(); };
            btnInstall = MakeButton(pageSelect, "开始安装  →", 610, 484, 166, 44, true);
            btnInstall.Click += OnInstallClicked;
            chkAuto.Name = "chkAuto";
            chkLink.Name = "chkLink";
            btnInstall.Name = "btnInstall";
        }

        private void BuildProgressPage()
        {
            pageProgress = new Panel();
            pageProgress.BackColor = Theme.Paper;
            pageProgress.Bounds = new Rectangle(0, 152, 820, 548);
            Controls.Add(pageProgress);
            MakeLabel(pageProgress, "02  /  正在安装", 9.4f, FontStyle.Bold, Theme.Accent, 44, 18, 500, 23);
            lblProgressTitle = MakeLabel(pageProgress, "正在配置 Imee 输入法。", 22f, FontStyle.Bold, Theme.Ink, 42, 40, 730, 46);
            lblProgressSub = MakeLabel(pageProgress, "请保持窗口打开。首次部署由 librime 编译词库，通常需要约 30–60 秒。", 10f, FontStyle.Regular, Theme.Muted, 44, 91, 732, 28);

            RoundedPanel card = new RoundedPanel();
            card.Bounds = new Rectangle(44, 142, 732, 264);
            card.Radius = 16;
            pageProgress.Controls.Add(card);
            lblStage = MakeLabel(card, "准备安装…", 12f, FontStyle.Bold, Theme.Ink, 24, 19, 560, 28);
            lblPercent = MakeLabel(card, "0%", 11.5f, FontStyle.Bold, Theme.Accent, 594, 19, 114, 28);
            lblPercent.TextAlign = ContentAlignment.TopRight;
            progress = new ImeeProgress();
            progress.Bounds = new Rectangle(24, 57, 684, 12);
            card.Controls.Add(progress);
            txtLog = new TextBox();
            txtLog.Multiline = true;
            txtLog.ReadOnly = true;
            txtLog.ScrollBars = ScrollBars.Vertical;
            txtLog.BorderStyle = BorderStyle.None;
            txtLog.BackColor = Theme.LogBg;
            txtLog.ForeColor = Theme.Muted;
            txtLog.Font = new Font("Microsoft YaHei UI", 8.8f);
            txtLog.Bounds = new Rectangle(24, 86, 684, 158);
            txtLog.TabStop = false;
            card.Controls.Add(txtLog);

            btnBack = MakeButton(pageProgress, "返回修改", 488, 484, 122, 44, false);
            btnBack.Visible = false;
            btnBack.Click += delegate { if (!working) ShowPage(pageSelect); };
            btnRetry = MakeButton(pageProgress, "重新尝试", 624, 484, 152, 44, true);
            btnRetry.Visible = false;
            btnRetry.Click += OnRetryClicked;
            MakeLabel(pageProgress, "安装日志同时保存在 Imee 数据目录的 logs 中", 8.5f, FontStyle.Regular, Theme.Muted, 46, 482, 390, 22).Visible = false;
        }

        private void BuildDonePage()
        {
            pageDone = new Panel();
            pageDone.BackColor = Theme.Paper;
            pageDone.Bounds = new Rectangle(0, 152, 820, 548);
            Controls.Add(pageDone);
            MakeLabel(pageDone, "03  /  安装完成", 9.4f, FontStyle.Bold, Theme.Accent, 44, 16, 500, 23);
            MakeLabel(pageDone, "安装完成，开始使用 Imee。", 22f, FontStyle.Bold, Theme.Ink, 42, 38, 730, 46);
            lblDoneSummary = MakeLabel(pageDone, "Imee 已加入 Windows 输入法列表。按下面两个快捷键即可开始。", 10.2f, FontStyle.Regular, Theme.Muted, 44, 89, 732, 28);

            RoundedPanel badge = new BadgePanel();
            badge.Bounds = new Rectangle(44, 132, 76, 76);
            badge.Radius = 23;
            badge.FillColor = Theme.Pale;
            badge.BorderColor = Color.FromArgb(242, 217, 195);
            pageDone.Controls.Add(badge);
            MakeLabel(pageDone, "已经注册为系统输入法", 15f, FontStyle.Bold, Theme.Ink, 140, 133, 620, 34);
            MakeLabel(pageDone, "Imee 输入法  ·  中文（简体，中国）键盘", 9.4f, FontStyle.Regular, Theme.Muted, 140, 169, 620, 25);

            RoundedPanel hot1 = new RoundedPanel();
            hot1.Bounds = new Rectangle(44, 232, 354, 132);
            hot1.Radius = 16;
            pageDone.Controls.Add(hot1);
            MakeLabel(hot1, "Win + Space", 23f, FontStyle.Bold, Theme.Accent, 22, 15, 310, 45);
            MakeLabel(hot1, "切换输入法", 11.5f, FontStyle.Bold, Theme.Ink, 23, 67, 310, 25);
            MakeLabel(hot1, "按住 Win 再按空格，在列表中选择 Imee。", 8.8f, FontStyle.Regular, Theme.Muted, 23, 96, 310, 23);

            RoundedPanel hot2 = new RoundedPanel();
            hot2.Bounds = new Rectangle(422, 232, 354, 132);
            hot2.Radius = 16;
            pageDone.Controls.Add(hot2);
            MakeLabel(hot2, "Ctrl + `", 23f, FontStyle.Bold, Theme.Accent, 22, 15, 310, 45);
            MakeLabel(hot2, "打开状态菜单", 11.5f, FontStyle.Bold, Theme.Ink, 23, 67, 310, 25);
            MakeLabel(hot2, "在 Imee 中切换英文、繁简、注释等 YAML 开关。", 8.8f, FontStyle.Regular, Theme.Muted, 23, 96, 310, 23);

            lblStatus1 = MakeLabel(pageDone, "", 9.3f, FontStyle.Regular, Theme.Ink, 48, 378, 732, 25);
            lblStatus2 = MakeLabel(pageDone, "", 9.3f, FontStyle.Regular, Theme.Ink, 48, 404, 732, 25);
            lblStatus3 = MakeLabel(pageDone, "", 9.3f, FontStyle.Regular, Theme.Ink, 48, 430, 732, 25);
            lblDoneNote = MakeLabel(pageDone, "原始万象词库保持不变；学习记录和设置保存在当前用户的 Imee 数据目录。", 8.6f, FontStyle.Regular, Theme.Muted, 48, 457, 720, 24);
            lblDoneNote.BackColor = Theme.Paper;

            btnOpenDir = MakeButton(pageDone, "打开安装目录", 386, 490, 138, 44, false);
            btnOpenDir.Click += delegate { if (lastOutcome != null) OpenFolder(lastOutcome.InstallDir); };
            btnCloseDone = MakeButton(pageDone, "关闭", 536, 490, 86, 44, false);
            btnCloseDone.Click += delegate { Close(); };
            btnLaunch = MakeButton(pageDone, "启动 Imee 设置  →", 622, 490, 154, 44, true);
            btnLaunch.Font = new Font("Microsoft YaHei UI", 9.3f, FontStyle.Bold);
            btnLaunch.Click += delegate { if (lastOutcome != null && lastOutcome.Success) LaunchInstalledGui(lastOutcome.InstallDir); Close(); };
            btnLaunch.Name = "btnLaunch";
            btnOpenDir.Name = "btnOpenDir";
        }

        private void ShowPage(Panel page)
        {
            pageSelect.Visible = page == pageSelect;
            pageProgress.Visible = page == pageProgress;
            pageDone.Visible = page == pageDone;
            if (page == pageSelect) ActiveControl = txtWanxiang;
            else if (page == pageDone) ActiveControl = btnLaunch;
            else ActiveControl = btnRetry.Visible ? btnRetry : btnBack;
        }

        private static string NormalizeDir(string input)
        {
            string s = (input ?? "").Trim().Trim('"');
            if (s.Length == 0) return "";
            string full = Path.GetFullPath(s);
            string root = Path.GetPathRoot(full);
            if (!string.Equals(full, root, StringComparison.OrdinalIgnoreCase)) full = full.TrimEnd('\\');
            return full;
        }

        private static bool IsUnder(string path, string parent)
        {
            if (String.IsNullOrEmpty(path) || String.IsNullOrEmpty(parent)) return false;
            if (String.Equals(path, parent, StringComparison.OrdinalIgnoreCase)) return true;
            string p = parent.TrimEnd('\\') + "\\";
            return path.StartsWith(p, StringComparison.OrdinalIgnoreCase);
        }

        private static bool IsWanxiangDirectory(string dir)
        {
            try
            {
                if (!Directory.Exists(dir)) return false;
                string[] schemas = Directory.GetFiles(dir, "*.schema.yaml", SearchOption.TopDirectoryOnly);
                bool named = false;
                foreach (string f in schemas)
                {
                    string name = Path.GetFileName(f).ToLowerInvariant();
                    if (name.StartsWith("wanxiang") || name.StartsWith("moesoul") || name.StartsWith("rime_wanxiang")) { named = true; break; }
                }
                return named && File.Exists(Path.Combine(dir, "default.yaml")) && Directory.Exists(Path.Combine(dir, "dicts"));
            }
            catch { return false; }
        }

        private void UpdateWanxiangHint()
        {
            if (lblWanxiangHint == null) return;
            string value = txtWanxiang.Text.Trim();
            bool fromConfigured = SameDirectory(value, configuredWanxiang);
            bool fromLegacy = SameDirectory(value, legacyWanxiang);
            if (lblWanxiangTitle != null)
                lblWanxiangTitle.Text = fromConfigured ? "万象词库目录  ·  读取自现有 Imee 配置" : (IsWanxiangDirectory(value) ? "万象词库目录  ·  使用已有词库（只读）" : "万象词库安装位置  ·  推荐默认值（可修改）");
            if (value.Length == 0)
            {
                lblWanxiangHint.Text = "请输入一个可写的词库安装位置；全新安装无需该目录已存在。";
                lblWanxiangHint.ForeColor = Theme.Danger;
            }
            else if (fromConfigured && configuredWanxiangInvalid)
            {
                lblWanxiangHint.Text = "现有 Imee 配置指向的目录目前不可用；请恢复它，或浏览选择其他有效的万象目录。";
                lblWanxiangHint.ForeColor = Theme.Danger;
            }
            else if (IsWanxiangDirectory(value))
            {
                lblWanxiangHint.Text = fromConfigured ? "✓ 已读取现有 Imee 配置，升级将保留你的词库位置；部署不会写入这里。" : "✓ 已找到万象方案与 dicts，部署只读使用，不会写入这里。";
                lblWanxiangHint.ForeColor = Theme.Success;
            }
            else if (!Directory.Exists(value))
            {
                lblWanxiangHint.Text = "✓ 推荐保存此位置；现在无需已有词库。安装完成后在「Imee → 万象词库」下载官方最新版。";
                lblWanxiangHint.ForeColor = Theme.Accent;
            }
            else if (Directory.Exists(value) && Directory.GetFileSystemEntries(value).Length == 0)
            {
                lblWanxiangHint.Text = "✓ 空目录可作为托管安装位置；安装完成后在「Imee → 万象词库」下载官方最新版。";
                lblWanxiangHint.ForeColor = Theme.Accent;
            }
            else
            {
                lblWanxiangHint.Text = "此目录非空且不是可识别的万象词库；为避免覆盖文件，请改选不存在/空目录，或已有万象根目录。";
                lblWanxiangHint.ForeColor = Theme.Danger;
            }
        }

        private void BrowseFolder(TextBox target, string description, string initial)
        {
            using (FolderBrowserDialog d = new FolderBrowserDialog())
            {
                d.Description = description;
                d.ShowNewFolderButton = true;
                try
                {
                    if (!String.IsNullOrEmpty(initial) && Directory.Exists(initial)) d.SelectedPath = initial;
                    else if (!String.IsNullOrEmpty(initial))
                    {
                        string parent = Path.GetDirectoryName(initial.TrimEnd('\\'));
                        if (!String.IsNullOrEmpty(parent) && Directory.Exists(parent)) d.SelectedPath = parent;
                    }
                }
                catch { }
                if (d.ShowDialog(this) == DialogResult.OK)
                {
                    target.Text = d.SelectedPath;
                    lblSelectError.Text = "";
                }
            }
        }

        private bool ValidateSelection(out InstallConfig cfg, out string error, out Control focus)
        {
            cfg = null; error = ""; focus = null;
            string install, wanxiang;
            try { install = NormalizeDir(txtInstall.Text); }
            catch (Exception e) { error = "安装目录不是有效的 Windows 路径：" + e.Message; focus = txtInstall; return false; }
            if (install.Length == 0) { error = "请先填写或选择 Imee 的安装目录。"; focus = txtInstall; return false; }
            string root = Path.GetPathRoot(install).TrimEnd('\\');
            if (String.Equals(install, root, StringComparison.OrdinalIgnoreCase)) { error = "不能直接安装到磁盘根目录，请选择或输入一个子目录。"; focus = txtInstall; return false; }
            string win = NormalizeDir(Environment.GetFolderPath(Environment.SpecialFolder.Windows));
            if (IsUnder(install, win)) { error = "不能安装到 Windows 系统目录，请使用 Program Files 下的独立文件夹。"; focus = txtInstall; return false; }
            if (install.Length > 205) { error = "安装目录路径过长，请选择较短的路径（建议 205 个字符以内）。"; focus = txtInstall; return false; }
            try { wanxiang = NormalizeDir(txtWanxiang.Text); }
            catch (Exception e) { error = "万象目录不是有效的 Windows 路径：" + e.Message; focus = txtWanxiang; return false; }
            if (wanxiang.Length == 0) { error = "请填写推荐的万象词库安装位置，或选择已有的万象词库目录。"; focus = txtWanxiang; return false; }
            if (String.Equals(wanxiang, Path.GetPathRoot(wanxiang).TrimEnd('\\'), StringComparison.OrdinalIgnoreCase)) { error = "词库不能直接安装到磁盘根目录，请选择或输入一个子目录。"; focus = txtWanxiang; return false; }
            bool configuredInvalid = SameDirectory(wanxiang, configuredWanxiang) && configuredWanxiangInvalid;
            bool existingWanxiang = IsWanxiangDirectory(wanxiang);
            bool needsInstall = false;
            if (!existingWanxiang)
            {
                if (configuredInvalid)
                {
                    error = "现有 Imee 配置指向的万象目录不可用。请恢复原目录，或改选有效的万象目录／新的托管安装位置。";
                    focus = txtWanxiang; return false;
                }
                if (!Directory.Exists(wanxiang)) needsInstall = true;
                else
                {
                    try
                    {
                        if (Directory.GetFileSystemEntries(wanxiang).Length == 0) needsInstall = true;
                    }
                    catch (Exception e) { error = "无法检查词库安装位置：" + e.Message; focus = txtWanxiang; return false; }
                }
                if (!needsInstall)
                {
                    error = "该目录非空且不像万象词库根目录。为避免覆盖文件，请选择不存在的路径、空目录或有效的万象目录。";
                    focus = txtWanxiang; return false;
                }
            }
            if (IsUnder(install, wanxiang) || IsUnder(wanxiang, install))
            {
                error = "安装目录不能与万象词库目录重叠，以免运行时文件写进你的源词库。请分别选择两个独立目录。";
                focus = txtInstall; return false;
            }
            cfg = new InstallConfig();
            cfg.InstallDir = install;
            cfg.WanxiangDir = wanxiang;
            cfg.WanxiangNeedsInstall = needsInstall;
            cfg.Autostart = FindCheck(pageSelect, "chkAuto").Checked;
            cfg.DesktopShortcut = FindCheck(pageSelect, "chkLink").Checked;
            return true;
        }

        private static CheckBox FindCheck(Control parent, string name)
        {
            foreach (Control c in parent.Controls) if (c.Name == name && c is CheckBox) return (CheckBox)c;
            throw new InvalidOperationException("missing control " + name);
        }

        private void OnInstallClicked(object sender, EventArgs e)
        {
            if (working) return;
            if (!isAdmin)
            {
                lblSelectError.Text = "需要管理员权限。请关闭后右键安装程序，选择“以管理员身份运行”。";
                return;
            }
            InstallConfig cfg; string error; Control focus;
            if (!ValidateSelection(out cfg, out error, out focus))
            {
                lblSelectError.Text = error;
                if (focus != null) focus.Focus();
                return;
            }
            lblSelectError.Text = "";
            string registeredOld = DetectExistingInstallDir();
            string existingDir = registeredOld ?? (HasExistingInstallation(cfg.InstallDir) ? NormalizeDir(cfg.InstallDir) : null);
            if (existingDir != null)
            {
                string oldVersion = ExistingInstallVersion(existingDir);
                string message =
                    "检测到系统已经安装 Imee " + oldVersion + "：\r\n" + existingDir + "\r\n\r\n"
                    + "继续将先卸载旧版本：停止旧的引擎、托盘与助手进程，注销旧输入法注册，并移除旧程序文件。\r\n\r\n"
                    + "你的个人设置、词库、模型、日志和学习记录会保留，不会删除或改写万象词库；随后自动安装新版本并重新注册输入法。\r\n\r\n"
                    + "安装器会先把新版本完整解压到临时目录并校验，再切换版本；若桌面 Explorer 加载了旧输入法组件，会短暂重启桌面（任务栏闪一下后自动恢复）。\r\n\r\n"
                    + "是否卸载旧版本并安装新版本？";
                DialogResult answer = MessageBox.Show(this, message, "检测到旧版 Imee · 升级确认", MessageBoxButtons.YesNo, MessageBoxIcon.Question, MessageBoxDefaultButton.Button2);
                if (answer != DialogResult.Yes)
                {
                    lblSelectError.Text = "已取消升级；系统没有做任何改动。";
                    return;
                }
            }
            StartInstall(cfg);
        }

        private void OnRetryClicked(object sender, EventArgs e)
        {
            if (working) return;
            InstallConfig cfg; string error; Control focus;
            if (!ValidateSelection(out cfg, out error, out focus)) { ShowPage(pageSelect); lblSelectError.Text = error; return; }
            StartInstall(cfg);
        }

        private void ResetProgress()
        {
            txtLog.Text = "";
            progress.Value = 0;
            lblPercent.Text = "0%";
            lblStage.ForeColor = Theme.Ink;
            lblProgressTitle.Text = "正在配置 Imee 输入法。";
            lblProgressSub.Text = "请保持窗口打开。首次部署由 librime 编译词库，通常需要约 30–60 秒。";
            btnBack.Visible = false;
            btnRetry.Visible = false;
            btnRetry.Enabled = true;
            progress.Visible = true;
        }

        private void StartInstall(InstallConfig cfg)
        {
            working = true;
            lastOutcome = null;
            ResetProgress();
            ShowPage(pageProgress);
            Task.Run(delegate
            {
                InstallOutcome result;
                try { result = ExecuteInstall(cfg); }
                catch (Exception ex)
                {
                    result = new InstallOutcome { Success = false, Error = ex.Message, InstallDir = cfg.InstallDir, WanxiangDir = cfg.WanxiangDir };
                    Report("安装没有完成", progress.Value, Theme.Danger);
                    LogLine("错误：" + ex.Message);
                }
                try { BeginInvoke((Action)delegate { working = false; ShowOutcome(result); }); } catch { }
            });
        }

        private void Report(string stage, int percent, Color? color = null)
        {
            if (IsDisposed) return;
            try
            {
                BeginInvoke((Action)delegate
                {
                    if (IsDisposed || txtLog == null) return;
                    lblStage.Text = stage;
                    lblStage.ForeColor = color ?? Theme.Ink;
                    progress.Value = percent;
                    lblPercent.Text = progress.Value + "%";
                });
            }
            catch { }
        }

        private void LogLine(string line)
        {
            if (String.IsNullOrEmpty(line)) return;
            if (IsDisposed) return;
            try
            {
                BeginInvoke((Action)delegate
                {
                    if (IsDisposed || txtLog == null) return;
                    string clean = line.TrimEnd();
                    if (clean.Length == 0) return;
                    txtLog.AppendText(clean + Environment.NewLine);
                    txtLog.SelectionStart = txtLog.TextLength;
                    txtLog.ScrollToCaret();
                });
            }
            catch { }
        }

        private void LogBoth(string line, string prefix)
        {
            if (String.IsNullOrEmpty(line)) return;
            LogLine(String.IsNullOrEmpty(prefix) ? line : prefix + line);
        }

        /// <summary>Extract the embedded ZIP into installDir. Also exercised by the preview build.</summary>
        public static int ExtractPayload(string installDir, Action<string, int> status, string tsfFileName = "imee_tsf.dll")
        {
            Assembly asm = Assembly.GetExecutingAssembly();
            using (Stream res = asm.GetManifestResourceStream(PayloadResource))
            {
                if (res == null) throw new InvalidOperationException("安装程序没有内嵌组件载荷，请从完整发布包运行 Imee-Setup。");
                string root = Path.GetFullPath(installDir).TrimEnd('\\');
                string prefix = root + "\\";
                Directory.CreateDirectory(root);
                using (ZipArchive zip = new ZipArchive(res, ZipArchiveMode.Read))
                {
                    int total = zip.Entries.Count;
                    if (total == 0) throw new InvalidOperationException("安装载荷为空。");
                    int index = 0;
                    foreach (ZipArchiveEntry entry in zip.Entries)
                    {
                        string rel = entry.FullName.Replace('/', '\\').TrimStart('\\');
                        if (rel.Length > 0)
                        {
                            if (String.Equals(rel, "imee_tsf.dll", StringComparison.OrdinalIgnoreCase)) rel = tsfFileName;
                            string dest = Path.GetFullPath(Path.Combine(root, rel));
                            if (!dest.StartsWith(prefix, StringComparison.OrdinalIgnoreCase)) throw new InvalidOperationException("安装载荷包含非法路径：" + entry.FullName);
                            if (rel.EndsWith("\\"))
                            {
                                Directory.CreateDirectory(dest);
                            }
                            else
                            {
                                Directory.CreateDirectory(Path.GetDirectoryName(dest));
                                if (File.Exists(dest))
                                {
                                    FileAttributes attr = File.GetAttributes(dest);
                                    if ((attr & FileAttributes.ReadOnly) != 0) File.SetAttributes(dest, attr & ~FileAttributes.ReadOnly);
                                }
                                using (Stream input = entry.Open())
                                using (FileStream output = new FileStream(dest, FileMode.Create, FileAccess.Write, FileShare.None))
                                {
                                    input.CopyTo(output);
                                }
                            }
                        }
                        index++;
                        if (status != null && (index == total || (index % 4) == 0 || index == 1))
                        {
                            int percent = 5 + (int)Math.Round(index * 20.0 / total);
                            status("释放程序与运行时（" + index + " / " + total + "）", percent);
                        }
                    }
                }
            }
            return 0;
        }

        private InstallOutcome ExecuteInstall(InstallConfig cfg)
        {
            InstallOutcome outcome = new InstallOutcome();
            outcome.InstallDir = cfg.InstallDir;
            outcome.WanxiangDir = cfg.WanxiangDir;
            outcome.Autostart = cfg.Autostart;
            outcome.Preview = false;
            outcome.WanxiangNeedsInstall = cfg.WanxiangNeedsInstall;
            Report("检查安装环境", 2);
            LogLine("Imee 安装程序 · Windows x64");
            LogLine("安装目录：" + cfg.InstallDir);
            LogLine(cfg.WanxiangNeedsInstall ? "万象词库安装位置（等待下载）：" + cfg.WanxiangDir : "万象词库：" + cfg.WanxiangDir + "（只读）");
            if (!isAdmin) throw new InvalidOperationException("需要管理员权限才能写入安装目录并注册输入法。");
            string cli = Path.Combine(cfg.InstallDir, "imee-cli.exe");
            string engine = Path.Combine(cfg.InstallDir, "imee-engine.exe");
            string tray = Path.Combine(cfg.InstallDir, "imee-tray.exe");
            string dll = Path.Combine(cfg.InstallDir, "imee_tsf.dll");
            string gui = Path.Combine(cfg.InstallDir, "imee.exe");
            string voice = Path.Combine(cfg.InstallDir, "imee-voice-worker.exe");
            string aiHost = Path.Combine(cfg.InstallDir, "imee-ai-host.exe");
            string uiHost = Path.Combine(cfg.InstallDir, "imee-ui-host.exe");
            string home = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), "Imee");
            // Transactional upgrade: prepare and validate the entire new
            // generation in a sibling staging directory before touching the
            // working installation. User data lives in LocalAppData and is
            // never part of this directory swap.
            string previousDir = HasExistingInstallation(cfg.InstallDir) ? NormalizeDir(cfg.InstallDir) : DetectExistingInstallDir();
            if (previousDir != null)
            {
                string previousVersion = ExistingInstallVersion(previousDir);
                Report("检测到已安装的旧版本，准备升级", 3);
                LogLine("检测到现有 Imee " + previousVersion + "（" + previousDir + "）。先校验新版本，再事务式切换；保留个人设置与词库。");
            }
#if DEV_PREVIEW
            if (previewMode)
            {
                int[] marks = { 10, 28, 48, 74, 100 };
                string[] notes = { "释放程序与运行时（预览）", "注册到系统输入法列表（预览）", "配置后台引擎自动启动（预览）", "部署万象词库（预览）", "安装完成（预览）" };
                for (int i = 0; i < marks.Length; i++) { Report(notes[i], marks[i]); LogLine(notes[i]); Thread.Sleep(260); }
                outcome.Success = true; outcome.Registered = true; outcome.AddedToList = true; outcome.EngineStarted = true; outcome.Preview = true;
                return outcome;
            }
#endif
            string installParent = Path.GetDirectoryName(Path.GetFullPath(cfg.InstallDir).TrimEnd('\\'));
            string staging = Path.Combine(installParent, "." + Path.GetFileName(cfg.InstallDir) + ".imee-staging-" + Guid.NewGuid().ToString("N"));
            string backup = null;
            try
            {
                Report("解压并校验新版本到临时目录", 5);
                LogLine("准备新版本（不影响正在运行的旧版本）：" + staging);
                ExtractPayload(staging, delegate(string stage, int pct) { Report("隔离解压校验：" + stage, pct); });
                VerifyStagedInstall(staging);
                LogLine("✓ 新版本已完整解压到隔离目录，必需组件与文件大小校验通过。");
                if (previousDir != null)
                {
                    QuiesceExistingInstall(previousDir);
                    if (String.Equals(NormalizeDir(previousDir), NormalizeDir(cfg.InstallDir), StringComparison.OrdinalIgnoreCase))
                    {
                        backup = cfg.InstallDir.TrimEnd('\\') + ".imee-backup-" + DateTime.Now.ToString("yyyyMMdd-HHmmss");
                        MoveDirectoryWithShellRelease(previousDir, backup);
                        LogLine("✓ 旧版本已原子改名备份：" + backup);
                    }
                }
                if (Directory.Exists(cfg.InstallDir)) throw new InvalidOperationException("目标安装目录仍然存在，无法原子切换新版本：" + cfg.InstallDir);
                Directory.Move(staging, cfg.InstallDir);
                LogLine("✓ 新版本目录已原子切换到安装位置。");
            }
            catch
            {
                try { if (Directory.Exists(staging)) Directory.Delete(staging, true); } catch { }
                if (backup != null && Directory.Exists(backup) && !Directory.Exists(cfg.InstallDir))
                {
                    try { Directory.Move(backup, cfg.InstallDir); LogLine("已回滚目录切换，旧版本保持原样。"); } catch (Exception rollbackError) { LogLine("回滚目录失败，旧版本备份保留在 " + backup + "：" + rollbackError.Message); }
                }
                throw;
            }
            try
            {
            // Deploy before registering TSF or starting the engine. Once TSF is
            // registered, input hosts can wake imee-engine through spawn_daemon
            // while deploy is still writing build artifacts to the same workspace.
            if (cfg.WanxiangNeedsInstall)
            {
                Report("保存推荐词库位置 · 安装后下载官方最新版", 28);
                CliResult savePath = RunCli(cli, "configure-wanxiang --dir " + Quote(cfg.WanxiangDir), delegate(string s) { LogBoth(s, ""); }, 30000);
                if (savePath.ExitCode != 0) throw new InvalidOperationException("保存词库安装位置失败。" + Tail(savePath.All, 700));
                LogLine("✓ 已保存词库安装位置：" + cfg.WanxiangDir);
                LogLine("程序安装已完成；词库尚未下载。打开 Imee 设置 → 万象词库，点击下载官方最新万象即可完成初始化。");
            }
            else
            {
                Report("部署万象词库 · 首次编译由 librime 完成", 28);
                LogLine("开始部署万象。首次编译可能需要约 30–60 秒，请不要关闭窗口…");
                CliResult dep = RunCli(cli, "deploy --wanxiang " + Quote(cfg.WanxiangDir) + " --no-start", delegate(string s) { LogBoth(s, ""); }, 600000);
                if (dep.ExitCode != 0) throw new InvalidOperationException("万象词库部署失败。" + Tail(dep.All, 1200));
                LogLine("✓ 万象词库已由 librime 部署，源目录保持不变。");
            }

            Report("注册到 Windows 输入法列表", 68);
            LogLine("正在登记 TSF 语言配置与键盘分类…");
            CliResult reg = RunCli(cli, "register-tsf --dll " + Quote(dll), delegate(string s) { LogLine(s); }, 45000);
            if (reg.ExitCode != 0) throw new InvalidOperationException("系统输入法注册失败。" + Tail(reg.All, 700));
            outcome.Registered = true;
            outcome.AddedToList = Regex.IsMatch(reg.All, "加入当前用户输入法列表：成功") || Regex.IsMatch(reg.All, "\"added_to_input_list\"\\s*:\\s*true");
            if (outcome.AddedToList) LogLine("✓ 已加入当前用户的输入法列表，可用 Win+Space 切换。");
            else LogLine("提示：语言配置已登记，但 Windows 未确认自动加入当前用户列表；请按 Win+Space 检查或打开 Imee 设置。");

            Report("配置后台引擎", 78);
            using (RegistryKey run = Registry.CurrentUser.CreateSubKey(@"Software\Microsoft\Windows\CurrentVersion\Run"))
            {
                if (cfg.Autostart)
                {
                    run.SetValue("ImeeEngine", Quote(engine) + " --home " + Quote(home), RegistryValueKind.String);
                    if (File.Exists(tray)) run.SetValue("ImeeTray", Quote(tray) + " --home " + Quote(home), RegistryValueKind.String);
                    if (File.Exists(voice)) run.SetValue("ImeeVoice", Quote(voice) + " serve --home " + Quote(home), RegistryValueKind.String);
                    if (File.Exists(aiHost)) run.SetValue("ImeeAi", Quote(aiHost), RegistryValueKind.String);
                    if (File.Exists(uiHost)) run.SetValue("ImeeUiHost", Quote(uiHost) + " --broker --home " + Quote(home), RegistryValueKind.String);
                }
                else
                {
                    run.DeleteValue("ImeeEngine", false);
                    run.DeleteValue("ImeeTray", false);
                    run.DeleteValue("ImeeVoice", false);
                    run.DeleteValue("ImeeAi", false);
                    run.DeleteValue("ImeeUiHost", false);
                }
            }
            if (cfg.Autostart) LogLine("✓ 已设置登录 Windows 后自动启动引擎。");
            if (cfg.DesktopShortcut)
            {
                try
                {
                    string desktop = Environment.GetFolderPath(Environment.SpecialFolder.DesktopDirectory);
                    CreateShortcut(Path.Combine(desktop, "Imee 设置.lnk"), gui, "", cfg.InstallDir, "Imee 输入法设置", gui, 0);
                    LogLine("✓ 已创建桌面快捷方式“Imee 设置”。");
                }
                catch (Exception ex) { LogLine("提示：桌面快捷方式未创建（" + ex.Message + "），不影响输入法。"); }
            }

            Report("启动后台引擎", 92);
            outcome.EngineStarted = StartEngineAsUser(engine);
            if (outcome.EngineStarted) LogLine("✓ 后台引擎已就绪，可以立即输入。");
            else LogLine("提示：引擎将由登录启动项或第一次切换输入法时自动拉起。");
            if (File.Exists(tray)) StartTrayAsUser(tray, home);
            if (File.Exists(voice))
            {
                StartTrayAsUser(voice, home);
                LogLine("✓ 本地语音服务已启动：默认 Ctrl+Alt+V 可在任意输入框直接开始离线听写。");
            }
            if (File.Exists(aiHost))
            {
                StartTrayAsUser(aiHost, home);
                LogLine("✓ AI 助手常驻面板已启动：默认 Ctrl+Alt+Space 打开，Ctrl+Alt+I 中英翻译。");
            }
            Report("安装完成", 100);
                LogLine(cfg.WanxiangNeedsInstall
                    ? "安装完成。请打开 Imee 设置 → 万象词库下载官方最新词库；完成前可继续使用原输入法。"
                    : "安装完成。按 Win + Space 切换到 Imee；Ctrl + ` 打开状态菜单。");
            outcome.Success = true;
            if (backup != null)
            {
                try { Directory.Delete(backup, true); LogLine("✓ 已验证新版本成功启动，旧版本备份已清理。"); }
                catch (Exception cleanupError) { LogLine("提示：新版本已安装成功；旧版本备份暂时保留在 " + backup + "（" + cleanupError.Message + "），重启后可手动删除。"); }
            }
            return outcome;
            }
            catch
            {
                RollbackFailedUpgrade(cfg.InstallDir, backup, home);
                throw;
            }
        }

        private static readonly string[] ManagedProcessNames = new string[] { "imee-tray", "imee-ai-host", "imee-voice-worker", "imee-ui-host", "imee", "imee-engine" };

        private static bool IsProcessFromDirectory(Process p, string target, string processName)
        {
            try
            {
                if (p.HasExited) return false;
                string module = p.MainModule.FileName;
                return String.Equals(Path.GetFullPath(module), Path.Combine(target, processName + ".exe"), StringComparison.OrdinalIgnoreCase);
            }
            catch { return false; }
        }

        private static bool HasManagedProcesses(string target)
        {
            foreach (string processName in ManagedProcessNames)
            {
                foreach (Process p in Process.GetProcessesByName(processName))
                {
                    if (IsProcessFromDirectory(p, target, processName)) return true;
                }
            }
            return false;
        }

        /// <summary>
        /// Stop one exact installed generation. The tray is the supervisor
        /// that restarts the engine/AI; it must be stopped before its children.
        /// Matching by executable path keeps unrelated processes untouched.
        /// </summary>
        private bool StopMatchingProcesses(string target, string processName)
        {
            bool stoppedAny = false;
            foreach (Process p in Process.GetProcessesByName(processName))
            {
                if (!IsProcessFromDirectory(p, target, processName)) continue;
                try
                {
                    if (processName == "imee")
                    {
                        LogLine("关闭正在运行的旧 Imee 设置窗口…");
                        try { p.CloseMainWindow(); } catch { }
                        if (!p.WaitForExit(2500)) { p.Kill(); p.WaitForExit(2500); }
                    }
                    else if (processName == "imee-engine")
                    {
                        // CLI stop has already been attempted; give a final
                        // grace period before terminating a leftover process.
                        if (!p.WaitForExit(2500)) { p.Kill(); p.WaitForExit(2500); }
                    }
                    else
                    {
                        if (!p.WaitForExit(800)) { p.Kill(); p.WaitForExit(2500); }
                    }
                    stoppedAny = true;
                }
                catch { }
            }
            return stoppedAny;
        }

        /// <summary>
        /// Upgrade preflight: detect the existing generation, stop tray first,
        /// stop its engine, terminate remaining old helpers, wait until every
        /// matched process has exited, then unregister the old TSF/COM state.
        /// Never removes user data or the Wanxiang source.
        /// </summary>
        private void QuiesceExistingInstall(string installDir)
        {
            string target = Path.GetFullPath(installDir).TrimEnd('\\');
            string cli = Path.Combine(target, "imee-cli.exe");
            if (StopMatchingProcesses(target, "imee-tray")) LogLine("已停止旧托盘监督进程。");
            if (File.Exists(cli))
            {
                CliResult old = RunCli(cli, "stop", null, 12000);
                if (old.ExitCode == 0) LogLine("已请求旧引擎优雅退出。");
            }
            foreach (string processName in ManagedProcessNames)
            {
                StopMatchingProcesses(target, processName);
            }
            for (int attempt = 0; attempt < 40 && HasManagedProcesses(target); attempt++) Thread.Sleep(100);
            if (HasManagedProcesses(target))
                throw new InvalidOperationException("旧版 Imee 的后台进程仍在运行，无法安全替换程序文件。请关闭正在运行的 Imee 设置窗口后重试。");
            LogLine("已停止该目录下先前启动的全部旧进程。");
            // The new installer owns cleanup so it can back up, verify and roll
            // back; old self-deleting uninstall scripts are no longer executed.
            if (File.Exists(cli))
            {
                Report("注销旧版输入法组件（保留个人数据）", 3);
                CliResult removal = RunCli(cli, "unregister-tsf", null, 30000);
                if (removal.ExitCode != 0) LogLine("旧版注销返回非零状态，将继续覆盖安装并重新登记。" + Tail(removal.All, 400));
                else LogLine("已注销旧版 TSF 组件；个人设置、词库、模型与日志均保留。");
            }
        }

        private static void VerifyStagedInstall(string stage)
        {
            string[] required = { "imee.exe", "imee-cli.exe", "imee-engine.exe", "imee-tray.exe", "imee-ui-host.exe", "imee-voice-worker.exe", "imee-ai-host.exe", "imee_tsf.dll", "rime.dll", "data\\default.yaml" };
            long total = 0;
            foreach (string name in required)
            {
                string path = Path.Combine(stage, name);
                if (!File.Exists(path)) throw new InvalidOperationException("临时目录校验失败，缺少组件：" + name);
                long length = new FileInfo(path).Length;
                if (length <= 0) throw new InvalidOperationException("临时目录校验失败，组件为空：" + name);
                total += length;
            }
            string[] x86 = Directory.GetFiles(stage, "imee_tsf_*_x86.dll");
            if (x86.Length != 1 || new FileInfo(x86[0]).Length <= 0) throw new InvalidOperationException("临时目录校验失败：缺少唯一的 x86 TSF 组件。");
            if (!File.Exists(Path.Combine(stage, "BUILD-INFO.txt")) && !File.Exists(Path.Combine(stage, "RUNE-PREVIEW.txt"))) throw new InvalidOperationException("临时目录校验失败：缺少版本标记文件。");
            if (total < 50L * 1024 * 1024) throw new InvalidOperationException("临时目录校验失败：载荷大小异常。");
        }

        /// <summary>Restart only Explorer processes that actually mapped a DLL from the old Imee directory.</summary>
        private int ReleaseExplorerLocks(string directory)
        {
            string prefix = Path.GetFullPath(directory).TrimEnd('\\') + "\\";
            int restarted = 0;
            foreach (Process shell in Process.GetProcessesByName("explorer"))
            {
                bool holds = false;
                try
                {
                    foreach (ProcessModule module in shell.Modules)
                    {
                        string file = module.FileName;
                        if (!String.IsNullOrEmpty(file) && file.StartsWith(prefix, StringComparison.OrdinalIgnoreCase)) { holds = true; break; }
                    }
                }
                catch { continue; }
                if (!holds) continue;
                try
                {
                    LogLine("检测到 Explorer 正在加载旧目录组件，受控重启桌面以释放锁（任务栏会短暂消失后自动恢复）…");
                    shell.Kill();
                    shell.WaitForExit(3000);
                    restarted++;
                }
                catch (Exception ex) { LogLine("重启 Explorer 失败：" + ex.Message); }
            }
            if (restarted > 0) Thread.Sleep(1800);
            return restarted;
        }

        private void MoveDirectoryWithShellRelease(string source, string destination)
        {
            Exception last = null;
            for (int attempt = 0; attempt < 4; attempt++)
            {
                try
                {
                    Directory.Move(source, destination);
                    return;
                }
                catch (Exception ex)
                {
                    if (!(ex is IOException || ex is UnauthorizedAccessException)) throw;
                    last = ex;
                    if (attempt == 0 && ReleaseExplorerLocks(source) == 0) break;
                    Thread.Sleep(700);
                }
            }
            throw new InvalidOperationException("无法把旧版本目录改名为备份，可能仍有程序占用该目录：" + source + "。安装尚未替换旧版本；请关闭打开该目录的程序后重试。" + (last == null ? "" : " " + last.Message));
        }

        private void RollbackFailedUpgrade(string installDir, string backup, string home)
        {
            string target = Path.GetFullPath(installDir).TrimEnd('\\');
            LogLine("新版本激活失败，开始回滚…");
            try
            {
                foreach (string name in ManagedProcessNames) StopMatchingProcesses(target, name);
            }
            catch { }
            if (backup == null || !Directory.Exists(backup))
            {
                LogLine("未找到旧版本备份；个人数据和原始词库未受影响，可重新运行安装器重试。");
                return;
            }
            try
            {
                if (Directory.Exists(target))
                {
                    string failed = target + ".failed-" + DateTime.Now.ToString("yyyyMMdd-HHmmss");
                    Directory.Move(target, failed);
                }
                Directory.Move(backup, target);
                LogLine("✓ 已恢复旧版本程序目录。");
                string oldCli = Path.Combine(target, "imee-cli.exe");
                string oldDll = Path.Combine(target, "imee_tsf.dll");
                string oldTray = Path.Combine(target, "imee-tray.exe");
                if (File.Exists(oldCli) && File.Exists(oldDll))
                {
                    CliResult restore = RunCli(oldCli, "register-tsf --dll " + Quote(oldDll), delegate(string line) { if (!String.IsNullOrWhiteSpace(line)) LogLine("回滚注册：" + line.Trim()); }, 45000);
                    if (restore.ExitCode == 0 && File.Exists(oldTray)) StartTrayAsUser(oldTray, home);
                    LogLine(restore.ExitCode == 0 ? "✓ 已恢复旧版本输入法注册与托盘。" : "旧版本目录已恢复，但旧输入法注册返回失败；可重新运行安装器修复。");
                }
            }
            catch (Exception rollbackError)
            {
                LogLine("自动回滚未完全成功：" + rollbackError.Message + "；旧版本备份保留在 " + backup);
            }
        }

        private static string Tail(string text, int max)
        {
            if (String.IsNullOrEmpty(text)) return "";
            text = text.Trim();
            if (text.Length <= max) return "\n" + text;
            return "\n…" + text.Substring(text.Length - max);
        }

        private static string Quote(string value)
        {
            if (value == null) return "\"\"";
            StringBuilder sb = new StringBuilder("\"");
            int backslashes = 0;
            foreach (char c in value)
            {
                if (c == '\\') { backslashes++; continue; }
                if (c == '"')
                {
                    sb.Append('\\', backslashes * 2 + 1);
                    sb.Append('"');
                    backslashes = 0;
                }
                else
                {
                    if (backslashes > 0) { sb.Append('\\', backslashes); backslashes = 0; }
                    sb.Append(c);
                }
            }
            if (backslashes > 0) sb.Append('\\', backslashes * 2);
            sb.Append('"');
            return sb.ToString();
        }

        private CliResult RunCli(string exe, string arguments, Action<string> onLine, int timeoutMs)
        {
            CliResult result = new CliResult();
            StringBuilder stdout = new StringBuilder();
            StringBuilder stderr = new StringBuilder();
            ProcessStartInfo psi = new ProcessStartInfo();
            psi.FileName = exe;
            psi.Arguments = arguments;
            psi.UseShellExecute = false;
            psi.CreateNoWindow = true;
            psi.RedirectStandardOutput = true;
            psi.RedirectStandardError = true;
            psi.StandardOutputEncoding = Encoding.UTF8;
            psi.StandardErrorEncoding = Encoding.UTF8;
            psi.WorkingDirectory = Path.GetDirectoryName(exe);
            using (Process p = new Process())
            {
                p.StartInfo = psi;
                p.OutputDataReceived += delegate(object s, DataReceivedEventArgs e)
                {
                    if (e.Data == null) return;
                    lock (stdout) stdout.AppendLine(e.Data);
                    if (onLine != null) onLine(e.Data);
                };
                p.ErrorDataReceived += delegate(object s, DataReceivedEventArgs e)
                {
                    if (e.Data == null) return;
                    lock (stderr) stderr.AppendLine(e.Data);
                    if (onLine != null) onLine(e.Data);
                };
                p.Start();
                p.BeginOutputReadLine();
                p.BeginErrorReadLine();
                if (!p.WaitForExit(timeoutMs))
                {
                    result.TimedOut = true;
                    try { p.Kill(); } catch { }
                    result.ExitCode = -1;
                    result.StdErr = "进程超过 " + (timeoutMs / 1000) + " 秒未完成。";
                }
                else
                {
                    p.WaitForExit();
                    result.ExitCode = p.ExitCode;
                }
            }
            lock (stdout) result.StdOut = stdout.ToString();
            lock (stderr) result.StdErr = stderr.ToString();
            return result;
        }

        /// <summary>Launch through Explorer so the runtime inherits the interactive user's medium-integrity token.</summary>
        private static bool StartEngineAsUser(string engine)
        {
            try
            {
                ProcessStartInfo psi = new ProcessStartInfo("explorer.exe", Quote(engine));
                psi.UseShellExecute = false;
                Process.Start(psi);
            }
            catch { return false; }
            for (int i = 0; i < 60; i++)
            {
                Thread.Sleep(200);
                try
                {
                    foreach (Process p in Process.GetProcessesByName("imee-engine"))
                    {
                        try
                        {
                            string path = p.MainModule.FileName;
                            if (String.Equals(Path.GetFullPath(path), Path.GetFullPath(engine), StringComparison.OrdinalIgnoreCase)) return true;
                        }
                        catch { }
                    }
                }
                catch { }
            }
            return false;
        }

        /// <summary>Start the tray in the interactive user's session; failure never blocks installation.</summary>
        private static void StartTrayAsUser(string tray, string home)
        {
            try
            {
                // Explorer reliably launches a quoted executable path. Do not
                // append arguments here: they can be interpreted as a folder.
                // AppPaths::discover defaults to LocalAppData\Imee, the same
                // home passed on the Run key for subsequent logins.
                ProcessStartInfo psi = new ProcessStartInfo("explorer.exe", Quote(tray));
                psi.UseShellExecute = false;
                Process.Start(psi);
            }
            catch { }
        }

        private static void CreateShortcut(string linkPath, string target, string arguments, string workdir, string description, string iconPath, int iconIndex)
        {
            Type shellType = Type.GetTypeFromProgID("WScript.Shell");
            if (shellType == null) throw new InvalidOperationException("WScript.Shell 不可用");
            object shell = Activator.CreateInstance(shellType);
            object shortcut = null;
            try
            {
                shortcut = shellType.InvokeMember("CreateShortcut", BindingFlags.InvokeMethod, null, shell, new object[] { linkPath });
                Type t = shortcut.GetType();
                t.InvokeMember("TargetPath", BindingFlags.SetProperty, null, shortcut, new object[] { target });
                t.InvokeMember("Arguments", BindingFlags.SetProperty, null, shortcut, new object[] { arguments });
                t.InvokeMember("WorkingDirectory", BindingFlags.SetProperty, null, shortcut, new object[] { workdir });
                t.InvokeMember("Description", BindingFlags.SetProperty, null, shortcut, new object[] { description });
                t.InvokeMember("IconLocation", BindingFlags.SetProperty, null, shortcut, new object[] { iconPath + "," + iconIndex });
                t.InvokeMember("Save", BindingFlags.InvokeMethod, null, shortcut, null);
            }
            finally
            {
                if (shortcut != null) { try { Marshal.FinalReleaseComObject(shortcut); } catch { } }
                if (shell != null) { try { Marshal.FinalReleaseComObject(shell); } catch { } }
            }
        }

        private static void LaunchAsUser(string exeOrFolder)
        {
            try { Process.Start(new ProcessStartInfo("explorer.exe", Quote(exeOrFolder))); } catch { }
        }

        private static void LaunchInstalledGui(string installDir)
        {
            string gui = Path.Combine(installDir, "imee.exe");
            if (File.Exists(gui)) LaunchAsUser(gui);
        }

        private static void OpenFolder(string folder)
        {
            if (Directory.Exists(folder)) Process.Start("explorer.exe", Quote(folder));
        }

        private void ShowOutcome(InstallOutcome result)
        {
            lastOutcome = result;
            if (result.Success)
            {
                string preview = result.Preview ? "（预览构建：未执行系统注册）" : "";
                lblDoneSummary.Text = result.AddedToList
                    ? "Imee 已加入 Windows 输入法列表，现在即可切换并输入。" + preview
                    : "Imee 的语言配置已登记；请用 Win+Space 或在 Windows 设置中添加 Imee 键盘。" + preview;
                lblStatus1.Text = "✓  程序已安装到  " + result.InstallDir;
                lblStatus2.Text = result.AddedToList ? "✓  Windows TSF 已注册，并加入当前用户输入法列表" : "✓  Windows TSF 语言配置已登记（列表需确认）";
                lblStatus2.ForeColor = result.AddedToList ? Theme.Success : Theme.Accent;
                if (result.WanxiangNeedsInstall)
                {
                    lblStatus3.Text = "✓  已保存推荐词库位置；打开设置后下载官方最新版即可启用中文";
                    lblStatus3.ForeColor = Theme.Accent;
                }
                else if (result.EngineStarted) lblStatus3.Text = "✓  万象词库已部署，后台引擎正在运行";
                else lblStatus3.Text = "✓  万象词库已部署；引擎将在登录或首次切换时自动启动";
                lblStatus3.ForeColor = result.EngineStarted ? Theme.Success : Theme.Ink;
                lblStatus1.ForeColor = Theme.Ink;
                lblDoneNote.Text = result.WanxiangNeedsInstall
                    ? "Imee 程序已安装。词库尚未下载，请在「万象词库」页完成初始化；完成前可继续使用原有输入法。"
                    : (result.Autostart
                        ? "已启用自启动。原始万象词库保持不变；设置与学习记录保存在当前用户的 Imee 数据目录。"
                        : "原始万象词库保持不变；设置与学习记录保存在当前用户的 Imee 数据目录。");
                ShowPage(pageDone);
            }
            else
            {
                lblStage.Text = "安装没有完成";
                lblStage.ForeColor = Theme.Danger;
                lblProgressTitle.Text = "还有一个问题需要处理。";
                lblProgressTitle.ForeColor = Theme.Danger;
                lblProgressSub.Text = "已完成的阶段保留在日志中。修正提示后可以点“重新尝试”，无需重新下载。";
                lblPercent.Text = progress.Value + "%";
                progress.Visible = false;
                LogLine("— 未完成：" + (result.Error ?? "未知错误"));
                btnBack.Visible = true;
                btnRetry.Visible = true;
                btnRetry.ForeColor = Color.White;
                btnRetry.BackColor = Theme.Paper;
                ShowPage(pageProgress);
            }
        }

        private void OnFormClosing(object sender, FormClosingEventArgs e)
        {
            if (working)
            {
                e.Cancel = true;
            }
        }
    }

    internal static class Program
    {
        [STAThread]
        private static int Main(string[] args)
        {
#if DEV_PREVIEW
            if (args.Length >= 2 && args[0] == "--self-test-extract")
            {
                try
                {
                    InstallerForm.ExtractPayload(args[1], null);
                    return 0;
                }
                catch (Exception ex)
                {
                    try { File.WriteAllText(Path.Combine(Path.GetTempPath(), "imee-setup-preview-error.txt"), ex.ToString(), Encoding.UTF8); } catch { }
                    return 1;
                }
            }
#endif
            bool created;
            using (Mutex mutex = new Mutex(true, "Local\\ImeeSetupWizardSingleInstance", out created))
            {
                if (!created)
                {
                    MessageBox.Show("Imee 安装程序已经在运行。请切换到已打开的安装窗口。", "Imee 安装程序", MessageBoxButtons.OK, MessageBoxIcon.Information);
                    return 0;
                }
                Application.EnableVisualStyles();
                Application.SetCompatibleTextRenderingDefault(false);
                Application.Run(new InstallerForm(args));
            }
            return 0;
        }
    }
}
