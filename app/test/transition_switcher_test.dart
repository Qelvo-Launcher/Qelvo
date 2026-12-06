import 'package:flutter/widgets.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:qelvo/src/ui/transitions.dart';

class _Page extends StatefulWidget {
  const _Page({required this.onInit});

  final VoidCallback onInit;

  @override
  State<_Page> createState() => _PageState();
}

class _PageState extends State<_Page> {
  @override
  void initState() {
    super.initState();
    widget.onInit();
  }

  @override
  Widget build(BuildContext context) {
    return const ColoredBox(color: Color(0xFF000000));
  }
}

Widget _host(Widget child) {
  return Directionality(
    textDirection: TextDirection.ltr,
    child: MediaQuery(
      data: const MediaQueryData(),
      child: Center(child: SizedBox(width: 200, height: 100, child: child)),
    ),
  );
}

void main() {
  testWidgets('keeps the incoming page state after the transition', (
    tester,
  ) async {
    var firstInits = 0;
    var secondInits = 0;

    await tester.pumpWidget(
      _host(
        QTransitionSwitcher(
          child: KeyedSubtree(
            key: const ValueKey('first'),
            child: _Page(onInit: () => firstInits++),
          ),
        ),
      ),
    );
    expect(firstInits, 1);
    expect(secondInits, 0);

    await tester.pumpWidget(
      _host(
        QTransitionSwitcher(
          child: KeyedSubtree(
            key: const ValueKey('second'),
            child: _Page(onInit: () => secondInits++),
          ),
        ),
      ),
    );
    expect(secondInits, 1);

    // Let the transition finish and remove the outgoing page.
    await tester.pump(const Duration(milliseconds: 300));
    await tester.pump();

    expect(firstInits, 1);
    expect(secondInits, 1, reason: 'the incoming page must not be rebuilt');
  });
}
