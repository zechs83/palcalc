using Avalonia.Controls;
using Avalonia.Interactivity;

namespace PalCalc.UI.Avalonia.Views;

/// <summary>
/// Modal name box for presets. <see cref="AskAsync"/> returns the trimmed name, or
/// null when the user cancels. The validator returns an error, or empty when the
/// name can be used.
/// </summary>
public partial class NameDialog : Window
{
    private Func<string, string> _validate = _ => "";

    public NameDialog()
    {
        InitializeComponent();
        Opened += (_, _) =>
        {
            Input.Focus();
            Input.SelectAll();
        };
    }

    public static async Task<string?> AskAsync(
        Window owner,
        string title,
        string label,
        string initial,
        Func<string, string> validate)
    {
        var dialog = new NameDialog { Title = title, _validate = validate };
        dialog.Heading.Text = title;
        dialog.Label.Text = label;
        dialog.Input.Text = initial;
        dialog.Refresh();
        return await dialog.ShowDialog<string?>(owner);
    }

    private void Refresh()
    {
        var text = Input.Text ?? "";
        var error = _validate(text);
        // A blank box just disables Save; the message is for a clash.
        var showError = error.Length > 0 && text.Trim().Length > 0;
        Error.Text = error;
        Error.IsVisible = showError;
        SaveButton.IsEnabled = error.Length == 0;
    }

    private void OnTextChanged(object? sender, TextChangedEventArgs e) => Refresh();

    private void OnSave(object? sender, RoutedEventArgs e)
    {
        var text = Input.Text ?? "";
        if (_validate(text).Length > 0)
            return;
        Close(text.Trim());
    }

    private void OnCancel(object? sender, RoutedEventArgs e) => Close(null);
}
