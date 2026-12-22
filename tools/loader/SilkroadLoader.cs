using System;
using System.Diagnostics;
using System.Drawing;
using System.IO;
using System.Net.Sockets;
using System.Text;
using System.Threading;
using System.Windows.Forms;

namespace SilkroadLoader
{
    public class MainForm : Form
    {
        private static string debugFile = Path.Combine(AppDomain.CurrentDomain.BaseDirectory, "loader_debug.txt");

        private static void Dbg(string msg)
        {
            try { File.AppendAllText(debugFile, string.Format("[{0}] {1}\r\n", DateTime.Now.ToString("HH:mm:ss.fff"), msg)); } catch { }
        }

        private TextBox txtClientPath;
        private Button btnBrowse;
        private TextBox txtServerIp;
        private TextBox txtServerPort;
        private Label lblServerStatus;
        private Button btnCheckServer;
        private TextBox txtArgs;
        private Button btnLaunchOne;
        private Button btnLaunchTwo;
        private Button btnKillClients;
        private Label lblActiveClients;
        private TextBox rtbLog;

        [STAThread]
        public static void Main()
        {
            Dbg("Main started");
            AppDomain.CurrentDomain.UnhandledException += (s, e) =>
            {
                Dbg("Unhandled: " + e.ExceptionObject.ToString());
            };
            Application.ThreadException += (s, e) =>
            {
                Dbg("ThreadException: " + e.Exception.ToString());
            };

            try
            {
                Application.EnableVisualStyles();
                Application.SetCompatibleTextRenderingDefault(false);
                Dbg("Creating form");
                MainForm f = new MainForm();
                Dbg("Starting Application.Run");
                Application.Run(f);
                Dbg("Application.Run ended normally");
            }
            catch (Exception ex)
            {
                Dbg("Main catch: " + ex.ToString());
            }
        }

        public MainForm()
        {
            Dbg("Constructor started");
            InitializeComponent();
            this.FormClosing += (s, e) =>
            {
                Dbg("FormClosing: CloseReason = " + e.CloseReason.ToString());
            };
            this.Shown += (s, e) =>
            {
                Dbg("Form Shown event");
                CheckAndSetupHosts();
                CheckServerStatus();
                UpdateActiveClientCount();
            };
            Dbg("Constructor finished");
        }

        private void InitializeComponent()
        {
            Dbg("InitializeComponent started");
            this.Text = "Silkroad Online Loader — iSRO v1.696 (Multi-Client)";
            this.Size = new Size(580, 560);
            this.StartPosition = FormStartPosition.CenterScreen;
            this.FormBorderStyle = FormBorderStyle.FixedDialog;
            this.MaximizeBox = false;
            this.BackColor = Color.FromArgb(28, 29, 38);
            this.ForeColor = Color.White;
            this.Font = new Font("Segoe UI", 9.25f, FontStyle.Regular);

            Panel headerPanel = new Panel();
            headerPanel.Location = new Point(0, 0);
            headerPanel.Size = new Size(580, 60);
            headerPanel.BackColor = Color.FromArgb(20, 21, 28);

            Label lblTitle = new Label();
            lblTitle.Text = "SILKROAD ONLINE LOADER";
            lblTitle.Font = new Font("Segoe UI", 13.5f, FontStyle.Bold);
            lblTitle.ForeColor = Color.FromArgb(70, 160, 255);
            lblTitle.Location = new Point(15, 10);
            lblTitle.AutoSize = true;
            headerPanel.Controls.Add(lblTitle);

            Label lblSubTitle = new Label();
            lblSubTitle.Text = "Multi-Client Enabler & Gateway Connection Redirector";
            lblSubTitle.Font = new Font("Segoe UI", 8.5f, FontStyle.Regular);
            lblSubTitle.ForeColor = Color.FromArgb(160, 165, 180);
            lblSubTitle.Location = new Point(16, 35);
            lblSubTitle.AutoSize = true;
            headerPanel.Controls.Add(lblSubTitle);

            this.Controls.Add(headerPanel);

            int curY = 75;

            Label lblClient = new Label();
            lblClient.Text = "Client Executable (مسار الكلاينت):";
            lblClient.Location = new Point(20, curY);
            lblClient.AutoSize = true;
            lblClient.ForeColor = Color.FromArgb(210, 215, 230);
            this.Controls.Add(lblClient);
            curY += 22;

            txtClientPath = new TextBox();
            txtClientPath.Location = new Point(20, curY);
            txtClientPath.Size = new Size(430, 25);
            txtClientPath.BackColor = Color.FromArgb(40, 42, 54);
            txtClientPath.ForeColor = Color.White;
            txtClientPath.BorderStyle = BorderStyle.FixedSingle;
            txtClientPath.Text = FindDefaultClientPath();
            this.Controls.Add(txtClientPath);

            btnBrowse = new Button();
            btnBrowse.Text = "Browse...";
            btnBrowse.Location = new Point(460, curY - 1);
            btnBrowse.Size = new Size(95, 27);
            btnBrowse.BackColor = Color.FromArgb(50, 53, 68);
            btnBrowse.FlatStyle = FlatStyle.Flat;
            btnBrowse.FlatAppearance.BorderColor = Color.FromArgb(80, 85, 110);
            btnBrowse.Click += (s, e) => BrowseClientPath();
            this.Controls.Add(btnBrowse);
            curY += 38;

            Label lblIp = new Label();
            lblIp.Text = "Gateway IP:";
            lblIp.Location = new Point(20, curY);
            lblIp.AutoSize = true;
            lblIp.ForeColor = Color.FromArgb(210, 215, 230);
            this.Controls.Add(lblIp);

            Label lblPort = new Label();
            lblPort.Text = "Port:";
            lblPort.Location = new Point(190, curY);
            lblPort.AutoSize = true;
            lblPort.ForeColor = Color.FromArgb(210, 215, 230);
            this.Controls.Add(lblPort);

            Label lblArgs = new Label();
            lblArgs.Text = "Arguments:";
            lblArgs.Location = new Point(280, curY);
            lblArgs.AutoSize = true;
            lblArgs.ForeColor = Color.FromArgb(210, 215, 230);
            this.Controls.Add(lblArgs);
            curY += 20;

            txtServerIp = new TextBox();
            txtServerIp.Location = new Point(20, curY);
            txtServerIp.Size = new Size(155, 25);
            txtServerIp.BackColor = Color.FromArgb(40, 42, 54);
            txtServerIp.ForeColor = Color.White;
            txtServerIp.BorderStyle = BorderStyle.FixedSingle;
            txtServerIp.Text = "127.0.0.1";
            this.Controls.Add(txtServerIp);

            txtServerPort = new TextBox();
            txtServerPort.Location = new Point(190, curY);
            txtServerPort.Size = new Size(75, 25);
            txtServerPort.BackColor = Color.FromArgb(40, 42, 54);
            txtServerPort.ForeColor = Color.White;
            txtServerPort.BorderStyle = BorderStyle.FixedSingle;
            txtServerPort.Text = "15779";
            this.Controls.Add(txtServerPort);

            txtArgs = new TextBox();
            txtArgs.Location = new Point(280, curY);
            txtArgs.Size = new Size(170, 25);
            txtArgs.BackColor = Color.FromArgb(40, 42, 54);
            txtArgs.ForeColor = Color.White;
            txtArgs.BorderStyle = BorderStyle.FixedSingle;
            txtArgs.Text = "0 /18 0 0 2";
            this.Controls.Add(txtArgs);

            btnCheckServer = new Button();
            btnCheckServer.Text = "Check";
            btnCheckServer.Location = new Point(460, curY - 1);
            btnCheckServer.Size = new Size(95, 27);
            btnCheckServer.BackColor = Color.FromArgb(50, 53, 68);
            btnCheckServer.FlatStyle = FlatStyle.Flat;
            btnCheckServer.FlatAppearance.BorderColor = Color.FromArgb(80, 85, 110);
            btnCheckServer.Click += (s, e) => CheckServerStatus();
            this.Controls.Add(btnCheckServer);
            curY += 34;

            lblServerStatus = new Label();
            lblServerStatus.Text = "Checking server connectivity...";
            lblServerStatus.Location = new Point(20, curY);
            lblServerStatus.AutoSize = true;
            lblServerStatus.Font = new Font("Segoe UI", 9.0f, FontStyle.Bold);
            this.Controls.Add(lblServerStatus);

            lblActiveClients = new Label();
            lblActiveClients.Text = "Active Clients: 0";
            lblActiveClients.Location = new Point(420, curY);
            lblActiveClients.AutoSize = true;
            lblActiveClients.ForeColor = Color.FromArgb(170, 210, 255);
            this.Controls.Add(lblActiveClients);
            curY += 28;

            btnLaunchOne = new Button();
            btnLaunchOne.Text = "▶ Launch Client (تشغيل الكلاينت)";
            btnLaunchOne.Location = new Point(20, curY);
            btnLaunchOne.Size = new Size(210, 42);
            btnLaunchOne.BackColor = Color.FromArgb(37, 99, 235);
            btnLaunchOne.ForeColor = Color.White;
            btnLaunchOne.Font = new Font("Segoe UI", 10.0f, FontStyle.Bold);
            btnLaunchOne.FlatStyle = FlatStyle.Flat;
            btnLaunchOne.FlatAppearance.BorderSize = 0;
            btnLaunchOne.Cursor = Cursors.Hand;
            btnLaunchOne.Click += (s, e) => LaunchClientInstance();
            this.Controls.Add(btnLaunchOne);

            btnLaunchTwo = new Button();
            btnLaunchTwo.Text = "▶ Launch 2 Clients (تشغيل نسختين)";
            btnLaunchTwo.Location = new Point(240, curY);
            btnLaunchTwo.Size = new Size(210, 42);
            btnLaunchTwo.BackColor = Color.FromArgb(16, 149, 106);
            btnLaunchTwo.ForeColor = Color.White;
            btnLaunchTwo.Font = new Font("Segoe UI", 9.5f, FontStyle.Bold);
            btnLaunchTwo.FlatStyle = FlatStyle.Flat;
            btnLaunchTwo.FlatAppearance.BorderSize = 0;
            btnLaunchTwo.Cursor = Cursors.Hand;
            btnLaunchTwo.Click += (s, e) => LaunchMultipleClients(2);
            this.Controls.Add(btnLaunchTwo);

            btnKillClients = new Button();
            btnKillClients.Text = "⏹ Kill All";
            btnKillClients.Location = new Point(460, curY);
            btnKillClients.Size = new Size(95, 42);
            btnKillClients.BackColor = Color.FromArgb(185, 28, 28);
            btnKillClients.ForeColor = Color.White;
            btnKillClients.Font = new Font("Segoe UI", 9.0f, FontStyle.Bold);
            btnKillClients.FlatStyle = FlatStyle.Flat;
            btnKillClients.FlatAppearance.BorderSize = 0;
            btnKillClients.Cursor = Cursors.Hand;
            btnKillClients.Click += (s, e) => KillAllClients();
            this.Controls.Add(btnKillClients);
            curY += 52;

            Label lblLog = new Label();
            lblLog.Text = "Activity Log (سجل العمليات):";
            lblLog.Location = new Point(20, curY);
            lblLog.AutoSize = true;
            lblLog.ForeColor = Color.FromArgb(180, 185, 200);
            this.Controls.Add(lblLog);
            curY += 20;

            rtbLog = new TextBox();
            rtbLog.Multiline = true;
            rtbLog.ScrollBars = ScrollBars.Vertical;
            rtbLog.Location = new Point(20, curY);
            rtbLog.Size = new Size(535, 185);
            rtbLog.BackColor = Color.FromArgb(18, 19, 25);
            rtbLog.ForeColor = Color.FromArgb(200, 220, 240);
            rtbLog.BorderStyle = BorderStyle.FixedSingle;
            rtbLog.Font = new Font("Consolas", 8.75f, FontStyle.Regular);
            rtbLog.ReadOnly = true;
            this.Controls.Add(rtbLog);

            // Update active clients initially
            UpdateActiveClientCount();
            Log("Silkroad Loader initialized ready.");
            Dbg("InitializeComponent finished");
        }

        private string FindDefaultClientPath()
        {
            string p0 = @"D:\Projects\SR_Emulator\Silkroad\sro_client.exe";
            if (File.Exists(p0)) return p0;
            string p1 = Path.Combine(AppDomain.CurrentDomain.BaseDirectory, @"Silkroad\sro_client.exe");
            if (File.Exists(p1)) return p1;
            string p2 = Path.Combine(AppDomain.CurrentDomain.BaseDirectory, "sro_client.exe");
            if (File.Exists(p2)) return p2;
            string p3 = @"C:\Program Files (x86)\Silkroad\sro_client.exe";
            if (File.Exists(p3)) return p3;
            return p0;
        }

        private void BrowseClientPath()
        {
            using (OpenFileDialog ofd = new OpenFileDialog())
            {
                ofd.Title = "Select sro_client.exe";
                ofd.Filter = "Executable files (*.exe)|*.exe|All files (*.*)|*.*";
                ofd.InitialDirectory = Path.GetDirectoryName(txtClientPath.Text);
                if (ofd.ShowDialog() == DialogResult.OK)
                {
                    txtClientPath.Text = ofd.FileName;
                    Log("Selected client path: " + ofd.FileName);
                }
            }
        }

        private void CheckAndSetupHosts()
        {
            Dbg("CheckAndSetupHosts started");
            try
            {
                string ip = txtServerIp.Text.Trim();
                if (string.IsNullOrEmpty(ip)) ip = "127.0.0.1";
                string hostsPath = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.System), @"drivers\etc\hosts");
                if (File.Exists(hostsPath))
                {
                    string content = File.ReadAllText(hostsPath);
                    bool hasGw1 = content.Contains("gwgt1.joymax.com");
                    bool hasGw2 = content.Contains("gwgt2.joymax.com");

                    if (!hasGw1 || !hasGw2 || !content.Contains(ip + " gwgt1.joymax.com"))
                    {
                        StringBuilder sb = new StringBuilder();
                        sb.AppendLine();
                        sb.AppendLine(string.Format("{0} gwgt1.joymax.com", ip));
                        sb.AppendLine(string.Format("{0} gwgt2.joymax.com", ip));
                        File.AppendAllText(hostsPath, sb.ToString());
                        Log(string.Format("Configured DNS redirect in hosts: gwgt1.joymax.com -> {0}", ip));
                    }
                    else
                    {
                        Log(string.Format("DNS redirect verified in hosts: gwgt1.joymax.com -> {0}", ip));
                    }
                }
            }
            catch (Exception ex)
            {
                Log("Warning: Could not update hosts file: " + ex.Message);
            }
            Dbg("CheckAndSetupHosts finished");
        }

        private void CheckServerStatus()
        {
            Dbg("CheckServerStatus started");
            string ip = txtServerIp.Text.Trim();
            int port = 15779;
            int.TryParse(txtServerPort.Text.Trim(), out port);

            ThreadPool.QueueUserWorkItem((state) =>
            {
                Dbg("Testing TCP connections to " + ip);
                bool gwOk = TestTcp(ip, port);
                bool agentOk = TestTcp(ip, 15780);
                Dbg(string.Format("TCP results: gw={0}, agent={1}", gwOk, agentOk));

                try
                {
                    if (!this.IsDisposed && this.IsHandleCreated)
                    {
                        this.BeginInvoke(new Action(() =>
                        {
                            Dbg("BeginInvoke executing");
                            if (gwOk && agentOk)
                            {
                                lblServerStatus.ForeColor = Color.FromArgb(52, 211, 153);
                                lblServerStatus.Text = string.Format("🟢 Gateway ({0}): ONLINE | 🟢 Agent (15780): ONLINE", port);
                                Log(string.Format("Server status: Gateway {0}:{1} and Agent :15780 are ONLINE.", ip, port));
                            }
                            else if (gwOk)
                            {
                                lblServerStatus.ForeColor = Color.FromArgb(251, 191, 36);
                                lblServerStatus.Text = string.Format("🟡 Gateway ({0}): ONLINE | 🔴 Agent (15780): OFFLINE", port);
                                Log("Server status: Gateway is ONLINE, but Agent is OFFLINE.");
                            }
                            else
                            {
                                lblServerStatus.ForeColor = Color.FromArgb(248, 113, 113);
                                lblServerStatus.Text = string.Format("🔴 Gateway ({0}): OFFLINE — Server not reachable", port);
                                Log(string.Format("Server status: Connection failed to Gateway {0}:{1}.", ip, port));
                            }
                            Dbg("BeginInvoke finished");
                        }));
                    }
                }
                catch (Exception ex)
                {
                    Dbg("BeginInvoke error: " + ex.Message);
                }
            });
        }

        private bool TestTcp(string host, int port)
        {
            Socket s = null;
            try
            {
                s = new Socket(AddressFamily.InterNetwork, SocketType.Stream, ProtocolType.Tcp);
                IAsyncResult ar = s.BeginConnect(host, port, null, null);
                bool ok = ar.AsyncWaitHandle.WaitOne(1500, false);
                if (ok && s.Connected)
                {
                    s.EndConnect(ar);
                    s.Close();
                    return true;
                }
                if (s != null) s.Close();
                return false;
            }
            catch
            {
                try { if (s != null) s.Close(); } catch { }
                return false;
            }
        }

        private void LaunchClientInstance()
        {
            Dbg("LaunchClientInstance started");
            CheckAndSetupHosts();

            string exePath = txtClientPath.Text.Trim();
            if (!File.Exists(exePath))
            {
                MessageBox.Show("Client executable not found at:\n" + exePath, "File Not Found", MessageBoxButtons.OK, MessageBoxIcon.Error);
                Log("Error: Executable file not found: " + exePath);
                return;
            }

            string workDir = Path.GetDirectoryName(exePath);
            string args = txtArgs.Text.Trim();

            try
            {
                ProcessStartInfo psi = new ProcessStartInfo();
                psi.FileName = exePath;
                psi.Arguments = args;
                psi.WorkingDirectory = workDir;
                psi.UseShellExecute = true;

                Process p = Process.Start(psi);
                if (p != null)
                {
                    Log(string.Format("Launched client instance: PID {0} with args '{1}'", p.Id, args));
                    Dbg(string.Format("Launched client PID {0}", p.Id));
                }
                UpdateActiveClientCount();
            }
            catch (Exception ex)
            {
                MessageBox.Show("Failed to launch client: " + ex.Message, "Launch Error", MessageBoxButtons.OK, MessageBoxIcon.Error);
                Log("Launch error: " + ex.Message);
                Dbg("Launch error: " + ex.Message);
            }
        }

        private void LaunchMultipleClients(int count)
        {
            ThreadPool.QueueUserWorkItem((state) =>
            {
                for (int i = 1; i <= count; i++)
                {
                    if (!this.IsDisposed && this.IsHandleCreated)
                    {
                        this.BeginInvoke(new Action(() =>
                        {
                            Log(string.Format("Launching client instance {0} of {1}...", i, count));
                            LaunchClientInstance();
                        }));
                    }
                    if (i < count) Thread.Sleep(3000);
                }
            });
        }

        private void KillAllClients()
        {
            try
            {
                Process[] procs = Process.GetProcessesByName("sro_client");
                Process[] procsMc = Process.GetProcessesByName("sro_client_mc");
                int total = procs.Length + procsMc.Length;

                foreach (Process p in procs)
                {
                    try { p.Kill(); } catch { }
                }
                foreach (Process p in procsMc)
                {
                    try { p.Kill(); } catch { }
                }

                Log(string.Format("Terminated {0} active client process(es).", total));
                Dbg(string.Format("Terminated {0} client processes", total));
                UpdateActiveClientCount();
            }
            catch (Exception ex)
            {
                Log("Kill clients error: " + ex.Message);
            }
        }

        private void UpdateActiveClientCount()
        {
            try
            {
                Process[] procs = Process.GetProcessesByName("sro_client");
                Process[] procsMc = Process.GetProcessesByName("sro_client_mc");
                int count = procs.Length + procsMc.Length;
                if (!this.IsDisposed && this.IsHandleCreated)
                {
                    lblActiveClients.Text = string.Format("Active Clients: {0}", count);
                }
            }
            catch { }
        }

        private void Log(string msg)
        {
            string line = string.Format("[{0}] {1}\r\n", DateTime.Now.ToString("HH:mm:ss"), msg);
            if (rtbLog == null) return;
            if (rtbLog.InvokeRequired)
            {
                rtbLog.BeginInvoke(new Action(() =>
                {
                    rtbLog.AppendText(line);
                }));
            }
            else
            {
                rtbLog.AppendText(line);
            }
        }
    }
}
