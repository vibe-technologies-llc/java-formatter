package fixtures.presets;

import java.util.List;
import java.util.function.Supplier;

public class Tecnio {

    private final int[] values = new int[]{1, 2, 3};

    /**
     * Combines two values.
     *
     * @param first the first value
     * @param secondValue the second value
     * @return their sum
     */
    int combine(final int first, final int secondValue) {
        return first + secondValue;
    }

    void describe(final String name,
                  final List<String> aliases,
                  final Supplier<String> fallback,
                  final boolean verbose,
                  int depth,
                  final String separator) {
        @SuppressWarnings("unused")
        final String label = name;

        if (verbose) return;
        for (final String alias : aliases) if (alias.isEmpty()) continue;
        while (depth > 0) depth--;

        final Runnable task = new Runnable() {
            @Override
            public void run() {
            }
        };
        final String joined = aliases.stream()
            .map(String::trim)
            .filter(alias -> !alias.isEmpty())
            .findFirst()
            .orElse("none");
    }

    void nothing() {
    }

    interface Listener {

        void started();
        void stopped();

        void failed(Throwable cause);
    }

    record Point(int x, int y) {

        Point {
        }
    }

    enum Mode {
        ON, OFF
    }
}
