using System.ComponentModel;
using Avalonia;
using Avalonia.Controls;
using Avalonia.Controls.Presenters;
using Avalonia.Controls.Primitives;
using Avalonia.Input;
using Avalonia.Interactivity;
using Avalonia.VisualTree;
using PalCalc.UI.Avalonia.BreedingTree;
using PalCalc.UI.Avalonia.ViewModels;

namespace PalCalc.UI.Avalonia.Views;

public partial class BreedingTreeView : UserControl
{
    private Point? _drag;
    private bool _syncingScroll;
    private bool _scrollBarDrag;
    private bool _pendingScroll;
    private BreedingTreeViewModel? _tree;

    public BreedingTreeView()
    {
        InitializeComponent();
        NodeHost.ContainerPrepared += OnNodePrepared;
        TreeScroller.SizeChanged += (_, _) => PushViewport();
        TreeScroller.LayoutUpdated += (_, _) =>
        {
            PushViewport();
            // The extent is only real after layout. Applying the fit offset
            // earlier lets the ScrollViewer clamp it back to the corner.
            if (_pendingScroll)
                ApplyScroll();
        };
        TreeScroller.ScrollChanged += OnScrollChanged;
        TreeScroller.AddHandler(PointerPressedEvent, OnTunnelPressed, RoutingStrategies.Tunnel);
        TreeScroller.AddHandler(PointerReleasedEvent, OnTunnelReleased, RoutingStrategies.Tunnel);
        // Tunnel, and handled, so the wheel zooms even after the tree overflows.
        // A bubble handler loses to the ScrollViewer, which scrolls instead.
        Viewport.AddHandler(PointerWheelChangedEvent, OnWheel, RoutingStrategies.Tunnel);
        Viewport.PropertyChanged += (_, e) =>
        {
            if (e.Property.Name == nameof(Visual.IsEffectivelyVisible))
                PushViewport();
        };
        DataContextChanged += OnDataContextChanged;
        AttachedToVisualTree += (_, _) => PushViewport();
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

    private void OnDataContextChanged(object? sender, EventArgs e)
    {
        if (_tree is not null)
            _tree.PropertyChanged -= OnTreePropertyChanged;

        _tree = DataContext as BreedingTreeViewModel;
        if (_tree is not null)
            _tree.PropertyChanged += OnTreePropertyChanged;

        PushViewport();
        ApplyScroll();
    }

    private void OnTreePropertyChanged(object? sender, PropertyChangedEventArgs e)
    {
        if (e.PropertyName is nameof(BreedingTreeViewModel.ScrollX)
            or nameof(BreedingTreeViewModel.ScrollY)
            or nameof(BreedingTreeViewModel.Zoom))
        {
            _pendingScroll = true;
            ApplyScroll();
        }
    }

    private void PushViewport()
    {
        if (DataContext is not BreedingTreeViewModel tree)
            return;
        // A hidden tab can measure as 0×0. Wait until it is actually shown.
        if (!Viewport.IsEffectivelyVisible)
            return;

        // Bounds, not ScrollViewer.Viewport: Viewport shrinks when a scrollbar
        // appears, and fitting to that smaller size can make the bar flicker.
        var width = TreeScroller.Bounds.Width;
        var height = TreeScroller.Bounds.Height;
        if (width <= 1 || height <= 1)
            return;

        tree.SetViewport(width, height);
        ApplyScroll();
    }

    private void ApplyScroll()
    {
        if (DataContext is not BreedingTreeViewModel tree)
            return;

        _syncingScroll = true;
        TreeScroller.Offset = new Vector(tree.ScrollX, tree.ScrollY);
        _syncingScroll = false;

        if (Near(TreeScroller.Offset.X, tree.ScrollX) && Near(TreeScroller.Offset.Y, tree.ScrollY))
            _pendingScroll = false;
        else
            _pendingScroll = true;
    }

    private void OnScrollChanged(object? sender, ScrollChangedEventArgs e)
    {
        if (_syncingScroll || DataContext is not BreedingTreeViewModel tree)
            return;

        if (Near(TreeScroller.Offset.X, tree.ScrollX) && Near(TreeScroller.Offset.Y, tree.ScrollY))
            return;

        if (_scrollBarDrag)
        {
            // The user dragged a scrollbar. Remember that offset so the next zoom
            // keeps the same place, and don't refit over it on the next resize.
            tree.SetScroll(TreeScroller.Offset.X, TreeScroller.Offset.Y);
            return;
        }

        // Layout clamped the offset before the scaled tree had its real size.
        _pendingScroll = true;
    }

    private void OnTunnelPressed(object? sender, PointerPressedEventArgs e) =>
        _scrollBarDrag = IsScrollBar(e.Source);

    private void OnTunnelReleased(object? sender, PointerReleasedEventArgs e) =>
        _scrollBarDrag = false;

    private static bool IsScrollBar(object? source) =>
        source is Visual visual && (visual is ScrollBar || visual.FindAncestorOfType<ScrollBar>() is not null);

    private static bool Near(double left, double right) => Math.Abs(left - right) < 0.5;

    private void OnWheel(object? sender, PointerWheelEventArgs e)
    {
        if (DataContext is not BreedingTreeViewModel tree)
            return;

        var point = e.GetPosition(TreeScroller);
        // One notch is about 10%. The anchor is the cursor, so the card under it stays put.
        // Handled here, on the tunnel, so the ScrollViewer does not scroll instead.
        // Dragging a scrollbar still pans. The wheel always zooms.
        var factor = Math.Pow(1.1, e.Delta.Y);
        tree.ZoomAt(factor, point.X, point.Y);
        ApplyScroll();
        e.Handled = true;
    }

    private void OnPressed(object? sender, PointerPressedEventArgs e)
    {
        if (!e.GetCurrentPoint(TreeScroller).Properties.IsLeftButtonPressed)
            return;
        if (IsScrollBar(e.Source))
            return;

        _drag = e.GetPosition(TreeScroller);
        e.Pointer.Capture(TreeScroller);
        e.Handled = true;
    }

    private void OnMoved(object? sender, PointerEventArgs e)
    {
        if (_drag is not Point last || DataContext is not BreedingTreeViewModel tree)
            return;

        var now = e.GetPosition(TreeScroller);
        tree.PanBy(now.X - last.X, now.Y - last.Y);
        ApplyScroll();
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

    private void OnTargetCardSelected(object? sender, SelectionChangedEventArgs e)
    {
        if (DataContext is not BreedingTreeViewModel tree)
            return;
        if (e.AddedItems.Count == 0 || e.AddedItems[0] is not SavedTargetPalViewModel card)
            return;

        tree.TargetPals.Select(card);
    }

    private void OnTargetDeletePressed(object? sender, PointerPressedEventArgs e)
    {
        // Tunnel the press so the ListBox does not select the card we are removing.
        e.Handled = true;
        if (sender is Button { Command: { } command } button
            && command.CanExecute(button.CommandParameter))
        {
            command.Execute(button.CommandParameter);
        }
    }
}
