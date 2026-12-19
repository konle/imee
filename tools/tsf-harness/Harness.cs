// Development-only TSF activation harness for Imee.
// Hosts the registered Imee in-proc COM server in a real WinForms RichEdit
// window using a local-thread language profile (no machine-wide changes).
using System;
using System.Drawing;
using System.IO;
using System.Runtime.InteropServices;
using System.Windows.Forms;

[ComImport, Guid("71c6e74c-0f28-11d8-a82a-00065b84435c"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
interface ITfInputProcessorProfileMgr
{
    [PreserveSig] int ActivateProfile(uint profileType, ushort langId, ref Guid clsid, ref Guid guidProfile, IntPtr hkl, uint flags);
    [PreserveSig] int DeactivateProfile(uint profileType, ushort langId, ref Guid clsid, ref Guid guidProfile, IntPtr hkl, uint flags);
    [PreserveSig] int GetProfile(uint profileType, ushort langId, ref Guid clsid, ref Guid guidProfile, IntPtr hkl, IntPtr profile);
    [PreserveSig] int EnumProfiles(ushort langId, out IntPtr enumProfiles);
    [PreserveSig] int ReleaseInputProcessor(ref Guid clsid, uint flags);
    [PreserveSig] int RegisterProfile(ref Guid clsid, ushort langId, ref Guid guidProfile, [MarshalAs(UnmanagedType.LPWStr)] string desc, uint cchDesc, [MarshalAs(UnmanagedType.LPWStr)] string iconFile, uint cchIcon, uint iconIndex, IntPtr hkl, uint preferredLayout, [MarshalAs(UnmanagedType.Bool)] bool enabledByDefault, uint flags);
    [PreserveSig] int UnregisterProfile(ref Guid clsid, ushort langId, ref Guid guidProfile, uint flags);
}

static class Program
{
    [STAThread]
    static void Main(string[] args)
    {
        Application.EnableVisualStyles();
        Application.SetCompatibleTextRenderingDefault(false);
        Application.Run(new HostForm(args.Length > 0 ? args[0] : null));
    }
}

class HostForm : Form
{
    readonly RichTextBox box = new RichTextBox();
    readonly Label header = new Label();
    readonly string outputPath;
    ITfInputProcessorProfileMgr profiles;
    Guid ourClsid = new Guid("8E4B1F3A-2D76-4C9B-A7E1-5F0C3D8B6A21");
    Guid ourProfile = new Guid("D1C6B52E-9C4A-4D77-8F0D-9C4E7A2B1F63");
    int hrRegister = -1;
    int hrActivate = -1;

    public HostForm(string output)
    {
        outputPath = output;
        Text = "Imee TSF Harness";
        AutoScaleMode = AutoScaleMode.None;
        StartPosition = FormStartPosition.Manual;
        Location = new Point(100, 80);
        Size = new Size(980, 600);
        BackColor = Color.FromArgb(247, 243, 236);
        Font = new Font("Microsoft YaHei UI", 11f);

        header.Dock = DockStyle.Top;
        header.Height = 78;
        header.Padding = new Padding(22, 16, 22, 8);
        header.ForeColor = Color.FromArgb(42, 37, 33);
        header.Text = "Imee TSF Harness · RichEdit 文本服务兼容性测试";
        Controls.Add(header);

        var panel = new Panel { Dock = DockStyle.Fill, Padding = new Padding(22) };
        box.Dock = DockStyle.Fill;
        box.BackColor = Color.White;
        box.ForeColor = Color.FromArgb(42, 37, 33);
        box.BorderStyle = BorderStyle.FixedSingle;
        box.Font = new Font("Microsoft YaHei UI", 20f);
        box.AcceptsTab = true;
        box.Multiline = true;
        box.ScrollBars = RichTextBoxScrollBars.Vertical;
        panel.Controls.Add(box);
        Controls.Add(panel);
        panel.BringToFront();

        var poll = new Timer { Interval = 160 };
        poll.Tick += delegate { Save(); };
        poll.Start();
        FormClosing += delegate { Save(); };
    }

    protected override void OnShown(EventArgs e)
    {
        base.OnShown(e);
        box.Focus();
        try
        {
            profiles = (ITfInputProcessorProfileMgr)Activator.CreateInstance(Type.GetTypeFromCLSID(new Guid("33c53a50-f456-4884-b049-85fd643ecfed")));
            // TF_RP_LOCALPROCESS | TF_RP_LOCALTHREAD: this process/thread only.
            hrRegister = profiles.RegisterProfile(ref ourClsid, 0x0804, ref ourProfile, "Imee 万象输入法", 9, @"C:\Windows\System32\shell32.dll", 34, 43, IntPtr.Zero, 0, true, 4 | 8);
            if (hrRegister == 0)
                hrActivate = profiles.ActivateProfile(1, 0x0804, ref ourClsid, ref ourProfile, IntPtr.Zero, 0);
        }
        catch (Exception ex)
        {
            hrActivate = ex.HResult;
            box.Text = "ACTIVATION ERROR: " + ex.Message;
        }
        header.Text = string.Format("Imee TSF Harness · RegisterProfile(LOCAL) hr=0x{0:X8} · ActivateProfile hr=0x{1:X8}", hrRegister, hrActivate);
        Save();
    }

    void Save()
    {
        if (string.IsNullOrEmpty(outputPath)) return;
        try { File.WriteAllText(outputPath, box.Text, new System.Text.UTF8Encoding(false)); } catch { }
    }
}
