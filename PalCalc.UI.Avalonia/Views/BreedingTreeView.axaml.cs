using Avalonia;
using Avalonia.Controls;
using Avalonia.Controls.Presenters;
using Avalonia.Input;
using PalCalc.UI.Avalonia.BreedingTree;
using PalCalc.UI.Avalonia.ViewModels;

namespace PalCalc.UI.Avalonia.Views;

public partial class BreedingTreeView : UserControl
{
    private Point? _drag;

    public BreedingTreeView()
    {
        InitializeComponent();
        NodeHost.ContainerPrepared += OnNodePrepared;
        Viewport.SizeChanged += (_, _) => PushViewport();
        DataContextChanged += (_, _) => PushViewport();
    }

    private void OnNodePrepared(object? sender, ContainerPreparedEventArgs e)
    {
        if (e.Container is not Control container)
            return;

        // The item container, not the card border, is what the canvas positions.
        var node = container.DataContext as BreedingTreeNode
            ?? (container as ContentPresenter)?.Content as BreedingTreeNode;
        if (node is null)
            return;

        Canvas.SetLeft(container, node.X);
        Canvas.SetTop(container, node.Y);
    }

    private void PushViewport()
    {
        if (DataContext is BreedingTreeViewModel tree && Viewport.Bounds.Width > 1 && Viewport.Bounds.Height > 1)
            tree.SetViewport(Viewport.Bounds.Width, Viewport.Bounds.Height);
    }

    private void OnWheel(object? sender, PointerWheelEventArgs e)
    {
        if (DataContext is not BreedingTreeViewModel tree)
            return;

        var point = e.GetPosition(Viewport);
        // One notch is about 10%. The anchor is the cursor, so the card under it stays put.
        var factor = Math.Pow(1.1, e.Delta.Y);
        tree.ZoomAt(factor, point.X, point.Y);
        e.Handled = true;
    }

    private void OnPressed(object? sender, PointerPressedEventArgs e)
    {
        if (!e.GetCurrentPoint(Viewport).Properties.IsLeftButtonPressed)
            return;

        _drag = e.GetPosition(Viewport);
        e.Pointer.Capture(Viewport);
        e.Handled = true;
    }

    private void OnMoved(object? sender, PointerEventArgs e)
    {
        if (_drag is not Point last || DataContext is not BreedingTreeViewModel tree)
            return;

        var now = e.GetPosition(Viewport);
        tree.PanBy(now.X - last.X, now.Y - last.Y);
        _drag = now;
        e.Handled = true;
    }

    private void OnReleased(object? sender, PointerReleasedEventArgs e) => EndDrag(e.Pointer);

    private void OnCaptureLost(object? sender, PointerCaptureLostEventArgs e) => _drag = null;

    private void EndDrag(IPointer pointer)
    {
        if (_drag is null)
            return;

        _drag = null;
        pointer.Capture(null);
    }
}
