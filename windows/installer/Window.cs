using System;
using System.Diagnostics;
using System.Globalization;
using System.IO;
using System.Threading.Tasks;
using System.Windows;
using System.Windows.Automation;
using System.Windows.Controls;
using System.Windows.Input;
using System.Windows.Markup;
using System.Windows.Media;
using System.Windows.Media.Imaging;

namespace CotesSetup
{
    internal sealed class SetupWindow
    {
        private readonly Window window;
        private readonly Button action, close, russian, english;
        private readonly CheckBox desktop;
        private readonly ProgressBar progress;
        private readonly TextBlock headline, message, actionText;
        private bool ru, busy, ready;
        private int error;

        private static Stream Resource(string name)
        {
            return typeof(SetupWindow).Assembly.GetManifestResourceStream(name);
        }

        private static BitmapImage ImageFrom(string name)
        {
            var image = new BitmapImage();
            using (var stream = Resource(name))
            {
                image.BeginInit();
                image.CacheOption = BitmapCacheOption.OnLoad;
                image.StreamSource = stream;
                image.EndInit();
            }
            image.Freeze();
            return image;
        }

        internal SetupWindow(bool useRussian)
        {
            using (var markup = Resource("Window.xaml"))
                window = (Window)XamlReader.Load(markup);

            window.Icon = ImageFrom("Logo.png");
            ((Image)window.FindName("Logo")).Source = window.Icon;
            ((Border)window.FindName("Scene")).Background = new ImageBrush(ImageFrom("Dusk.jpg"));
            double scale = Math.Min(1.0, Math.Min(SystemParameters.WorkArea.Width / 750,
                SystemParameters.WorkArea.Height / 460));
            window.Width *= scale;
            window.Height *= scale;

            russian = (Button)window.FindName("Russian");
            english = (Button)window.FindName("English");
            action = (Button)window.FindName("Action");
            close = (Button)window.FindName("CloseButton");
            desktop = (CheckBox)window.FindName("Desktop");
            progress = (ProgressBar)window.FindName("Progress");
            headline = (TextBlock)window.FindName("Headline");
            message = (TextBlock)window.FindName("Message");
            actionText = (TextBlock)window.FindName("ActionText");
            desktop.IsChecked = Package.Desktop;
            ru = useRussian;
            Refresh();

            russian.Click += delegate { ru = true; Refresh(); };
            english.Click += delegate { ru = false; Refresh(); };
            close.Click += delegate { window.Close(); };
            action.Click += Continue;
            window.Closing += (s, e) => e.Cancel = busy;
            window.KeyDown += (s, e) => { if (e.Key == Key.Escape) window.Close(); };
            window.MouseLeftButtonDown += (s, e) => {
                if (e.LeftButton == MouseButtonState.Pressed) window.DragMove();
            };
        }

        private string Text(string russianText, string englishText)
        {
            return ru ? russianText : englishText;
        }

        private void Refresh()
        {
            window.Title = Text("Установка Cotes", "Cotes Setup");
            ((TextBlock)window.FindName("VersionText")).Text =
                Text("Установка", "Setup") + "   ·   " + Package.Release + "   ·   x64";
            russian.Background = english.Background = Brushes.Transparent;
            russian.Foreground = english.Foreground = Brushes.White;
            Button selected = ru ? russian : english;
            selected.Background = Brushes.FloralWhite;
            selected.Foreground = new SolidColorBrush(Color.FromRgb(36, 24, 59));
            close.ToolTip = Text("Закрыть", "Close");
            AutomationProperties.SetName(close, (string)close.ToolTip);
            close.IsEnabled = !busy;
            desktop.Content = Text("Ярлык на рабочем столе", "Create a desktop shortcut");
            desktop.Visibility = busy || ready ? Visibility.Collapsed : Visibility.Visible;
            headline.Text = Text("Открыл — и пишешь.", "Open and write.");
            message.Text = Text("Установим Cotes для вашего профиля и добавим ярлык в меню «Пуск».",
                                "Install Cotes for your Windows account and add it to the Start menu.");
            actionText.Text = Package.Managed ? Text("Переустановить", "Reinstall") : Text("Установить", "Install");

            if (busy)
            {
                headline.Text = Text("Устанавливаем…", "Installing…");
                message.Text = Text("Копируем файлы и создаём ярлыки.", "Copying files and creating shortcuts.");
            }
            if (ready)
            {
                headline.Text = Text("Всё готово!", "All set!");
                message.Text = Text("Cotes уже в меню «Пуск». Можно открыть приложение и начать писать.",
                                    "Cotes is in your Start menu. Open the app to start writing.");
                actionText.Text = Text("Открыть Cotes", "Open Cotes");
                ((System.Windows.Shapes.Path)window.FindName("Arrow")).Data =
                    Geometry.Parse("M1 10H19M11 2L19 10L11 18");
            }
            if (error != 0)
            {
                headline.Text = Text("Ещё один шаг", "One more step");
                message.Text = Explain(error);
                if (!ready) actionText.Text = Text("Повторить", "Try again");
            }
            action.Visibility = busy ? Visibility.Hidden : Visibility.Visible;
            progress.Visibility = busy ? Visibility.Visible : Visibility.Collapsed;
            progress.IsIndeterminate = busy;
            AutomationProperties.SetName(action, actionText.Text);
        }

        private string Explain(int code)
        {
            switch (code)
            {
                case -10: return Text("Дождитесь синхронизации и выйдите из Cotes через значок в трее.",
                                      "Wait for sync to finish and quit Cotes from the system tray.");
                case -11: return Text("Не удалось открыть Cotes. Попробуйте запустить его из меню «Пуск».",
                                      "Could not open Cotes. Try opening it from the Start menu.");
                case Package.FolderConflict: return Text("Папка Programs\\Cotes уже занята. Переместите прежнюю копию приложения и повторите.",
                    "Programs\\Cotes is in use. Move your existing portable copy and try again.");
                case Package.LinkConflict: return Text("Ярлык Cotes уже существует. Переименуйте старый ярлык и повторите.",
                    "A Cotes shortcut already exists. Rename the old shortcut and try again.");
                case Package.NewerVersion: return Text("У вас уже установлена более новая версия Cotes.",
                    "A newer version of Cotes is already installed.");
                case 1618: return Text("Дождитесь завершения другой установки Windows и повторите.",
                    "Wait for the other Windows installation to finish, then try again.");
                case 3010: return Text("Для завершения установки перезагрузите Windows.",
                    "Restart Windows to finish the installation.");
                default: return Text("Ошибка установки. Проверьте свободное место и права доступа. Код ",
                    "Installation failed. Check free space and access permissions. Code ") + code + ".";
            }
        }

        private async void Continue(object sender, RoutedEventArgs args)
        {
            if (busy) return;
            if (ready)
            {
                try
                {
                    Process.Start(new ProcessStartInfo(Package.Executable) {
                        WorkingDirectory = Package.DirectoryPath, UseShellExecute = false
                    });
                    window.Close();
                }
                catch (Exception) { error = -11; Refresh(); }
                return;
            }

            bool createShortcut = desktop.IsChecked == true;
            error = 0;
            busy = true;
            Refresh();
            try
            {
                error = await Task.Run(() => {
                    bool running = false;
                    using (var current = Process.GetCurrentProcess())
                    {
                        foreach (var p in Process.GetProcessesByName("Cotes"))
                        using (p)
                            if (p.Id != current.Id && p.SessionId == current.SessionId) running = true;
                    }
                    return running ? -10 : Package.Install(createShortcut);
                });
                ready = error == 0 && File.Exists(Package.Executable);
                if (!ready && error == 0) error = 1603;
            }
            catch (Exception ex) { error = ex.HResult; }
            finally { busy = false; Refresh(); }
        }

        [STAThread]
        private static void Main()
        {
            bool ru = CultureInfo.CurrentUICulture.TwoLetterISOLanguageName == "ru";
            if (Environment.OSVersion.Version.Major < 10)
            {
                MessageBox.Show(ru ? "Нужна Windows 10 или 11 x64." : "Windows 10 or 11 x64 is required.", "Cotes");
                return;
            }
            var app = new Application();
            app.Run(new SetupWindow(ru).window);
        }
    }
}
