using LeagueAccountSwitcher.Helpers;
using LeagueAccountSwitcher.ViewModels;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;

namespace LeagueAccountSwitcher.Views;

public sealed partial class SettingsDialog : ContentDialog
{
    public SettingsDialog(SettingsViewModel viewModel)
    {
        ViewModel = viewModel;
        InitializeComponent();
        Closed += (_, _) =>
        {
            XamlRoot.Changed -= OnRootChanged;
            ViewModel.CheckForUpdatesCommand.Cancel();
        };
    }

    public SettingsViewModel ViewModel { get; }

    private async void OnOpened(ContentDialog sender, ContentDialogOpenedEventArgs args)
    {
        XamlRoot.Changed += OnRootChanged;
        SizeContent(XamlRoot);
        await ViewModel.DetectPathsAsync();
    }

    private void OnRootChanged(XamlRoot root, XamlRootChangedEventArgs args) => SizeContent(root);

    private void SizeContent(XamlRoot root)
    {
        // Reserve space for the title, command row, dialog margins and window title bar.
        SettingsScroll.MaxHeight = Math.Clamp(root.Size.Height - 240, 64, 680);
        SettingsScroll.MaxWidth = Math.Clamp(root.Size.Width - 112, 120, 460);
    }

    private async void OnPrimary(ContentDialog sender, ContentDialogButtonClickEventArgs args)
    {
        await args.CloseOnSuccessAsync(ViewModel.SaveAsync);
        if (args.Cancel)
            SettingsScroll.ChangeView(null, 0, null);
    }
}
