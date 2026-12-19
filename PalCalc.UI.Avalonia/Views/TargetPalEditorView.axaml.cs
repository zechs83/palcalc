using Avalonia.Controls;
using Avalonia.Input;
using Avalonia.Interactivity;
using Avalonia.VisualTree;

namespace PalCalc.UI.Avalonia.Views;

public partial class TargetPalEditorView : UserControl
{
    public TargetPalEditorView()
    {
        InitializeComponent();
    }

    private void OnPickerGotFocus(object? sender, RoutedEventArgs e) => OpenDropDown(sender);

    private void OnPickerPressed(object? sender, PointerPressedEventArgs e) => OpenDropDown(sender);

    private void OnPalChevronClick(object? sender, RoutedEventArgs e) => OpenDropDown(PalPicker);

    private void OnSlotChevronClick(object? sender, RoutedEventArgs e)
    {
        if (sender is not Control button)
            return;

        var picker = button.FindAncestorOfType<Grid>()?.GetVisualDescendants().OfType<AutoCompleteBox>().FirstOrDefault();
        OpenDropDown(picker);
    }

    private static void OpenDropDown(object? sender)
    {
        if (sender is AutoCompleteBox box)
            box.IsDropDownOpen = true;
    }
}
