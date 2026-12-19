using Avalonia.Controls;
using Avalonia.Interactivity;

namespace PalCalc.UI.Avalonia.Views;

/// <summary>
/// Modal confirm box. <see cref="AskAsync"/> returns true only when the user clicks the
/// confirm button; Cancel, Escape, or closing the window all return false.
/// </summary>
public partial class ConfirmDialog : Window
{
    public ConfirmDialog()
    {
        InitializeComponent();
    }

    public static async Task<bool> AskAsync(Window owner, string title, string message, string confirmLabel)
    {
        var dialog = new ConfirmDialog { Title = title };
        dialog.Heading.Text = title;
        dialog.Message.Text = message;
        dialog.ConfirmButton.Content = confirmLabel;
        return await dialog.ShowDialog<bool>(owner);
    }

    private void OnConfirm(object? sender, RoutedEventArgs e) => Close(true);

    private void OnCancel(object? sender, RoutedEventArgs e) => Close(false);
}
