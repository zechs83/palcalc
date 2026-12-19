using Avalonia;
using Avalonia.Controls;
using Avalonia.Controls.Primitives;
using Avalonia.Input;
using Avalonia.Interactivity;
namespace PalCalc.UI.Avalonia.Views;

/// <summary>
/// Searchable dropdown used by the Pal and passive pickers. The closed control
/// is one ComboBox-shaped box with the chevron inside. The text box and chevron
/// open an opaque popup list. Typing filters that list. A click commits the
/// row under the pointer, even after the list has been scrolled.
/// </summary>
public partial class SearchableDropDown : UserControl
{
    public static readonly StyledProperty<System.Collections.IEnumerable?> ItemsSourceProperty =
        AvaloniaProperty.Register<SearchableDropDown, System.Collections.IEnumerable?>(nameof(ItemsSource));

    public static readonly StyledProperty<object?> SelectedItemProperty =
        AvaloniaProperty.Register<SearchableDropDown, object?>(nameof(SelectedItem), defaultBindingMode: global::Avalonia.Data.BindingMode.TwoWay);

    public static readonly StyledProperty<string> TextProperty =
        AvaloniaProperty.Register<SearchableDropDown, string>(nameof(Text), "", defaultBindingMode: global::Avalonia.Data.BindingMode.TwoWay);

    public static readonly StyledProperty<string> PlaceholderTextProperty =
        AvaloniaProperty.Register<SearchableDropDown, string>(nameof(PlaceholderText), "");

    public static readonly StyledProperty<global::Avalonia.Controls.Templates.IDataTemplate?> ItemTemplateProperty =
        AvaloniaProperty.Register<SearchableDropDown, global::Avalonia.Controls.Templates.IDataTemplate?>(nameof(ItemTemplate));

    private readonly List<object> _visible = [];
    private bool _syncing;
    // TextBox raises TextChanged a moment after its Text is set, after _syncing is
    // already false again. Without this, writing the chosen label looked like typing
    // and reopened the popup Choose had just closed, so a pick needed a second click.
    private string? _programmaticText;
    private bool _ready;

    public SearchableDropDown()
    {
        InitializeComponent();
        // ListBoxItem marks the pointer release as handled when it selects the row, so a
        // plain PointerReleased handler on the list never ran and the popup stayed open
        // after a mouse pick. handledEventsToo lets the click commit the row and close.
        Choices.AddHandler(PointerReleasedEvent, OnChoiceReleased, RoutingStrategies.Bubble, handledEventsToo: true);
        _ready = true;
        Input.PlaceholderText = PlaceholderText;
        Choices.ItemTemplate = ItemTemplate;
        RefreshVisible();
    }

    public System.Collections.IEnumerable? ItemsSource
    {
        get => GetValue(ItemsSourceProperty);
        set => SetValue(ItemsSourceProperty, value);
    }

    public object? SelectedItem
    {
        get => GetValue(SelectedItemProperty);
        set => SetValue(SelectedItemProperty, value);
    }

    public string Text
    {
        get => GetValue(TextProperty);
        set => SetValue(TextProperty, value);
    }

    public string PlaceholderText
    {
        get => GetValue(PlaceholderTextProperty);
        set => SetValue(PlaceholderTextProperty, value);
    }

    public global::Avalonia.Controls.Templates.IDataTemplate? ItemTemplate
    {
        get => GetValue(ItemTemplateProperty);
        set => SetValue(ItemTemplateProperty, value);
    }

    /// <summary>Rows currently shown in the popup, after the live filter.</summary>
    public IReadOnlyList<object> VisibleItems => _visible;

    public bool IsDropDownOpen => DropPopup.IsOpen;

    /// <summary>
    /// Opens the popup and rebuilds the visible rows from the current text.
    /// </summary>
    public void Open()
    {
        RefreshVisible();
        HighlightCurrentOrFirst();
        // Match the popup to the closed box so a wide Pal picker doesn't open a
        // skinny list, and a narrow sidebar still gets a readable width.
        DropSurface.MinWidth = Math.Max(180, Bounds.Width);
        DropPopup.IsOpen = true;
    }

    public void Close() => DropPopup.IsOpen = false;

    /// <summary>
    /// Commits one exact item, updates the box text, and closes the popup.
    /// </summary>
    public void Choose(object? item)
    {
        if (item is null)
            return;

        _syncing = true;
        try
        {
            SelectedItem = item;
            Text = DisplayOf(item);
            SetInputText(Text);
        }
        finally
        {
            _syncing = false;
        }

        Close();
    }

    /// <summary>
    /// Clears the box and the selection. Used when the user empties the text.
    /// </summary>
    public void ClearSelection()
    {
        _syncing = true;
        try
        {
            SelectedItem = null;
            Text = "";
            SetInputText("");
        }
        finally
        {
            _syncing = false;
        }

        RefreshVisible();
    }

    protected override void OnPropertyChanged(AvaloniaPropertyChangedEventArgs change)
    {
        base.OnPropertyChanged(change);
        if (!_ready)
            return;

        if (change.Property == ItemsSourceProperty || change.Property == ItemTemplateProperty)
        {
            Choices.ItemTemplate = ItemTemplate;
            RefreshVisible();
        }
        else if (change.Property == PlaceholderTextProperty)
        {
            Input.PlaceholderText = PlaceholderText;
        }
        else if (change.Property == TextProperty && !_syncing)
        {
            if (!string.Equals(Input.Text, Text, StringComparison.Ordinal))
                SetInputText(Text ?? "");
            RefreshVisible();
        }
        else if (change.Property == SelectedItemProperty && !_syncing && SelectedItem is not null)
        {
            var display = DisplayOf(SelectedItem);
            if (!string.Equals(Text, display, StringComparison.Ordinal))
            {
                _syncing = true;
                Text = display;
                SetInputText(display);
                _syncing = false;
            }
        }
    }

    private void OnInputGotFocus(object? sender, RoutedEventArgs e) => Chrome.Classes.Set("focused", true);

    private void OnInputLostFocus(object? sender, RoutedEventArgs e)
    {
        if (!DropPopup.IsOpen)
            Chrome.Classes.Set("focused", false);
    }

    private void OnInputPressed(object? sender, PointerPressedEventArgs e)
    {
        // Open on the text box itself. Do not reopen from focus changes, which
        // can fire again while a popup row is being clicked.
        if (!DropPopup.IsOpen)
            Open();
    }

    private void OnChevronClick(object? sender, RoutedEventArgs e)
    {
        if (DropPopup.IsOpen)
            Close();
        else
            Open();
        Input.Focus();
    }

    private void OnInputTextChanged(object? sender, TextChangedEventArgs e)
    {
        if (!_ready || _syncing)
            return;

        var text = Input.Text ?? "";
        if (_programmaticText is not null)
        {
            var ours = string.Equals(text, _programmaticText, StringComparison.Ordinal);
            _programmaticText = null;
            if (ours)
                return;
        }

        _syncing = true;
        Text = text;
        _syncing = false;

        if (string.IsNullOrWhiteSpace(text))
        {
            if (SelectedItem is not null)
            {
                _syncing = true;
                SelectedItem = null;
                _syncing = false;
            }
        }

        RefreshVisible();
        if (Input.IsFocused && !DropPopup.IsOpen)
            Open();
        else
            HighlightCurrentOrFirst();
    }

    private void OnInputKeyDown(object? sender, KeyEventArgs e)
    {
        if (e.Key == Key.Escape)
        {
            Close();
            e.Handled = true;
            return;
        }

        if (e.Key == Key.Down)
        {
            if (!DropPopup.IsOpen)
                Open();
            MoveHighlight(1);
            e.Handled = true;
            return;
        }

        if (e.Key == Key.Up)
        {
            if (!DropPopup.IsOpen)
                Open();
            MoveHighlight(-1);
            e.Handled = true;
            return;
        }

        if (e.Key == Key.Enter)
        {
            var pick = Choices.SelectedItem ?? _visible.FirstOrDefault();
            if (pick is not null)
                Choose(pick);
            e.Handled = true;
        }
    }

    private void OnChoiceReleased(object? sender, PointerReleasedEventArgs e)
    {
        // Use the row that was released, not a later SelectedItem rewrite.
        if (e.Source is Control source)
        {
            var item = source.DataContext;
            if (item is not null && _visible.Contains(item))
            {
                Choose(item);
                e.Handled = true;
            }
        }
    }

    private void OnPopupClosed(object? sender, EventArgs e)
    {
        if (!Input.IsFocused)
            Chrome.Classes.Set("focused", false);

        // After a dismiss, put the chosen label back if the user only typed a filter.
        if (SelectedItem is not null && string.IsNullOrWhiteSpace(Input.Text) == false)
        {
            var display = DisplayOf(SelectedItem);
            if (!VisibleItemsMatchTypedText())
            {
                _syncing = true;
                Text = display;
                SetInputText(display);
                _syncing = false;
            }
        }
    }

    private bool VisibleItemsMatchTypedText()
    {
        var typed = (Input.Text ?? "").Trim();
        if (SelectedItem is null)
            return typed.Length == 0;
        return string.Equals(typed, DisplayOf(SelectedItem), StringComparison.OrdinalIgnoreCase)
            || string.Equals(typed, SelectedItem.ToString(), StringComparison.OrdinalIgnoreCase);
    }

    private void RefreshVisible()
    {
        _visible.Clear();
        var query = (Input?.Text ?? Text ?? "").Trim();
        var selectedDisplay = SelectedItem is null ? "" : DisplayOf(SelectedItem);
        // If the box still shows the chosen label, list everything so a click
        // can replace it. A partial search filters.
        var filter = SelectedItem is not null
            && string.Equals(query, selectedDisplay, StringComparison.OrdinalIgnoreCase)
            ? ""
            : query;

        if (ItemsSource is null)
        {
            Choices.ItemsSource = _visible.ToList();
            return;
        }

        foreach (var item in ItemsSource)
        {
            if (item is null)
                continue;
            if (filter.Length == 0 || DisplayOf(item).Contains(filter, StringComparison.OrdinalIgnoreCase)
                || (item.ToString() ?? "").Contains(filter, StringComparison.OrdinalIgnoreCase))
            {
                _visible.Add(item);
            }
        }

        Choices.ItemsSource = _visible.ToList();
    }

    private void HighlightCurrentOrFirst()
    {
        if (SelectedItem is not null)
        {
            var index = _visible.FindIndex(item => ReferenceEquals(item, SelectedItem) || Equals(item, SelectedItem));
            if (index >= 0)
            {
                Choices.SelectedIndex = index;
                Choices.ScrollIntoView(SelectedItem);
                return;
            }
        }

        Choices.SelectedIndex = _visible.Count > 0 ? 0 : -1;
    }

    private void MoveHighlight(int delta)
    {
        if (_visible.Count == 0)
            return;

        var next = Choices.SelectedIndex < 0 ? 0 : Choices.SelectedIndex + delta;
        next = Math.Clamp(next, 0, _visible.Count - 1);
        Choices.SelectedIndex = next;
        Choices.ScrollIntoView(_visible[next]);
    }

    /// <summary>
    /// Writes the text box from code. The late TextChanged for this exact text is
    /// ignored, so it can't filter the list or reopen the popup.
    /// </summary>
    private void SetInputText(string text)
    {
        if (string.Equals(Input.Text ?? "", text, StringComparison.Ordinal))
            return;

        _programmaticText = text;
        Input.Text = text;
    }

    private static string DisplayOf(object item) => item.ToString() ?? "";
}
