using Avalonia.Controls;
using Avalonia.Interactivity;

namespace PalCalc.UI.Avalonia.Views;

public partial class TargetPalEditorView : UserControl
{
    public TargetPalEditorView()
    {
        InitializeComponent();
    }

    // Every Presets menu action closes the menu first, so a name or confirm
    // dialog doesn't open on top of it. The button's command does the work.
    private void OnPresetMenuAction(object? sender, RoutedEventArgs e) =>
        PresetsButton.Flyout?.Hide();
}
