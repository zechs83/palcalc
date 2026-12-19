using Avalonia.Controls;
using Avalonia.Interactivity;
using Avalonia.Threading;

namespace PalCalc.UI.Avalonia.Views;

public partial class TargetPalEditorView : UserControl
{
    public TargetPalEditorView()
    {
        InitializeComponent();
    }

    // Every Presets menu action closes the menu so a name or confirm dialog doesn't
    // open on top of it. The close is posted: Click runs before the button's command,
    // and closing right away detaches the button, so its command would never run.
    private void OnPresetMenuAction(object? sender, RoutedEventArgs e) =>
        Dispatcher.UIThread.Post(() => PresetsButton.Flyout?.Hide());
}
