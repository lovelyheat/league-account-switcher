using Microsoft.UI;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Media;
using Windows.UI.ViewManagement;

namespace LeagueAccountSwitcher.Controls;

public static class TierPalette
{
    private static readonly AccessibilitySettings Accessibility = new();

    public static Brush TextBrush(string? tier, ElementTheme theme, bool colored)
    {
        if (Accessibility.HighContrast)
            return (Brush)Application.Current.Resources["TextFillColorPrimaryBrush"];

        if (!colored)
            return new SolidColorBrush(theme == ElementTheme.Dark ? ColorHelper.FromArgb(255, 240, 240, 240) : ColorHelper.FromArgb(255, 32, 32, 32));

        var (onLight, onDark) = tier switch
        {
            "IRON" => (0x655951u, 0xCCBDB4u),
            "BRONZE" => (0x86471Eu, 0xE8AD82u),
            "SILVER" => (0x465E71u, 0xC3D3E1u),
            "GOLD" => (0x795100u, 0xEBC775u),
            "PLATINUM" => (0x146561u, 0x86D7CFu),
            "EMERALD" => (0x14633Eu, 0x84DCA8u),
            "DIAMOND" => (0x2D54A0u, 0xA2C3FFu),
            "MASTER" => (0x713B99u, 0xD8B1FAu),
            "GRANDMASTER" => (0xA52D3Cu, 0xFFA6AFu),
            "CHALLENGER" => (0x116078u, 0x9BDDEEu),
            _ => (0x515D6Du, 0xB9C2CFu),
        };

        var rgb = theme == ElementTheme.Dark ? onDark : onLight;
        return new SolidColorBrush(ColorHelper.FromArgb(0xFF, (byte)(rgb >> 16), (byte)(rgb >> 8), (byte)rgb));
    }
}
