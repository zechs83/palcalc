using Avalonia.Controls;
using Avalonia.Interactivity;

namespace PalCalc.UI.Avalonia.Views;

/// <summary>Credits and licenses. Opened from the About button on the tab bar.</summary>
public partial class AboutWindow : Window
{
    public AboutWindow()
    {
        InitializeComponent();
    }

    private void OnClose(object? sender, RoutedEventArgs e) => Close();
}
