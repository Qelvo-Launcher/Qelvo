import 'package:flutter/widgets.dart';

/// Fades and slides between children that share the same space.
///
/// [direction] is `1` when the new child should enter from the right (forward
/// navigation) and `-1` when it should enter from the left (going back). The
/// outgoing child is moved in the opposite direction, so pages feel like they
/// are being pushed and popped instead of simply disappearing.
///
/// Both children are stretched to fill the available space, so this widget
/// must be placed where it receives bounded constraints.
///
/// [child] must have a stable [Key] that changes when the content changes. The
/// key is reused for the transition layer, which keeps the incoming subtree
/// alive when the outgoing layer is removed at the end.
class QTransitionSwitcher extends StatefulWidget {
  const QTransitionSwitcher({
    super.key,
    required this.child,
    this.direction = 1,
    this.duration = const Duration(milliseconds: 220),
    this.distance = 0.025,
  });

  final Widget child;
  final int direction;
  final Duration duration;

  /// Horizontal travel as a fraction of the available width.
  final double distance;

  @override
  State<QTransitionSwitcher> createState() => _QTransitionSwitcherState();
}

class _QTransitionSwitcherState extends State<QTransitionSwitcher>
    with SingleTickerProviderStateMixin {
  late final AnimationController _controller = AnimationController(
    vsync: this,
    duration: widget.duration,
    value: 1,
  );
  late final CurvedAnimation _curve = CurvedAnimation(
    parent: _controller,
    curve: Curves.easeOutCubic,
  );

  late Animation<double> _incomingOpacity;
  late Animation<Offset> _incomingSlide;
  late Animation<double> _outgoingOpacity;
  late Animation<Offset> _outgoingSlide;

  late Widget _incoming;
  Widget? _outgoing;
  int _direction = 1;

  @override
  void initState() {
    super.initState();
    _incoming = widget.child;
    _controller.addStatusListener(_handleStatus);
    _prepareAnimations(_direction);
  }

  void _prepareAnimations(int direction) {
    final distance = direction * widget.distance;
    _incomingOpacity = _curve;
    _incomingSlide = Tween<Offset>(
      begin: Offset(distance, 0),
      end: Offset.zero,
    ).animate(_curve);
    _outgoingOpacity = ReverseAnimation(_curve);
    _outgoingSlide = Tween<Offset>(
      begin: Offset.zero,
      end: Offset(-distance, 0),
    ).animate(_curve);
  }

  void _handleStatus(AnimationStatus status) {
    if (status == AnimationStatus.completed && _outgoing != null && mounted) {
      setState(() => _outgoing = null);
    }
  }

  @override
  void didUpdateWidget(QTransitionSwitcher oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (Widget.canUpdate(oldWidget.child, widget.child)) {
      _incoming = widget.child;
      return;
    }
    if (MediaQuery.maybeOf(context)?.disableAnimations ?? false) {
      _outgoing = null;
      _incoming = widget.child;
      _controller.value = 1;
      return;
    }
    _outgoing = _incoming;
    _incoming = widget.child;
    _direction = widget.direction;
    _prepareAnimations(_direction);
    _controller
      ..duration = widget.duration
      ..forward(from: 0);
  }

  @override
  void dispose() {
    _controller.removeStatusListener(_handleStatus);
    _curve.dispose();
    _controller.dispose();
    super.dispose();
  }

  Widget _layer({
    required Widget child,
    required Animation<double> opacity,
    required Animation<Offset> slide,
    required bool outgoing,
  }) {
    return Positioned.fill(
      // Keep the layer identity tied to the page, so the incoming subtree is
      // preserved when the outgoing layer is removed at the end.
      key: child.key,
      child: IgnorePointer(
        ignoring: outgoing,
        child: ExcludeFocus(
          excluding: outgoing,
          child: ExcludeSemantics(
            excluding: outgoing,
            child: FadeTransition(
              opacity: opacity,
              child: SlideTransition(
                position: slide,
                child: RepaintBoundary(child: child),
              ),
            ),
          ),
        ),
      ),
    );
  }

  @override
  Widget build(BuildContext context) {
    final outgoing = _outgoing;
    return ClipRect(
      child: Stack(
        fit: StackFit.expand,
        children: [
          if (outgoing != null)
            _layer(
              child: outgoing,
              opacity: _outgoingOpacity,
              slide: _outgoingSlide,
              outgoing: true,
            ),
          _layer(
            child: _incoming,
            opacity: _incomingOpacity,
            slide: _incomingSlide,
            outgoing: false,
          ),
        ],
      ),
    );
  }
}

/// Cross-fades between different children with a small upward drift.
///
/// Give the [child] a [Key] that changes whenever the content should animate
/// (for example the selected instance id). Updates that keep the same key are
/// passed straight through without animating.
class QFadeSwitcher extends StatelessWidget {
  const QFadeSwitcher({
    super.key,
    required this.child,
    this.duration = const Duration(milliseconds: 180),
    this.offset = const Offset(0, 0.02),
  });

  final Widget child;
  final Duration duration;
  final Offset offset;

  @override
  Widget build(BuildContext context) {
    final reduceMotion =
        MediaQuery.maybeOf(context)?.disableAnimations ?? false;
    return AnimatedSwitcher(
      duration: reduceMotion ? Duration.zero : duration,
      switchInCurve: Curves.easeOutCubic,
      switchOutCurve: Curves.easeInCubic,
      layoutBuilder: (currentChild, previousChildren) => Stack(
        alignment: Alignment.topLeft,
        children: [...previousChildren, ?currentChild],
      ),
      transitionBuilder: (child, animation) => FadeTransition(
        opacity: animation,
        child: SlideTransition(
          position: Tween<Offset>(
            begin: offset,
            end: Offset.zero,
          ).animate(animation),
          child: RepaintBoundary(child: child),
        ),
      ),
      child: child,
    );
  }
}
