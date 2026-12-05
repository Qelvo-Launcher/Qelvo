import 'package:fluent_ui/fluent_ui.dart';
import 'package:material_symbols_icons/symbols.dart';

/// Asset names for the brand marks shipped with Qelvo.
String? loaderIconAsset(String kind) {
  return switch (kind) {
    'fabric' => 'fabric',
    'quilt' => 'quilt',
    'forge' => 'forge',
    'neoforge' => 'neoforge',
    'legacyfabric' => 'legacyfabric',
    '' => 'minecraft',
    _ => null,
  };
}

String? sourceIconAsset(String source) {
  return switch (source) {
    'modrinth' => 'modrinth',
    'curseforge' => 'curseforge',
    _ => null,
  };
}

class BrandIcon extends StatelessWidget {
  const BrandIcon(this.asset, {super.key, this.size = 24, this.radius = 4});

  final String asset;
  final double size;
  final double radius;

  @override
  Widget build(BuildContext context) {
    return ClipRRect(
      borderRadius: BorderRadius.circular(radius),
      child: Image.asset(
        'assets/icons/$asset.png',
        width: size,
        height: size,
        fit: BoxFit.contain,
        filterQuality: FilterQuality.medium,
        errorBuilder: (context, error, stack) => SizedBox(
          width: size,
          height: size,
          child: Icon(
            Symbols.broken_image,
            size: size * 0.7,
            color: FluentTheme.of(context).resources.textFillColorTertiary,
          ),
        ),
      ),
    );
  }
}
