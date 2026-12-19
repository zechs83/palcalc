using Avalonia.Controls;
using Avalonia.Interactivity;

namespace PalCalc.UI.Avalonia.Views;

/// <summary>The full license texts. Opened from the About window's Licenses button.</summary>
public partial class LicensesWindow : Window
{
    public LicensesWindow()
    {
        InitializeComponent();
    }

    private void OnClose(object? sender, RoutedEventArgs e) => Close();
}
