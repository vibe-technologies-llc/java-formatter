package fixtures.basics;

import java.util.List;
import java.util.function.Supplier;

public class HouseStyle {

    private final int[] values = new int[]{1, 2, 3};

    /**
     * Combines two values.
     *
     * @param first the first value
     * @param secondValue the second value
     * @return their sum
     */
    int combine(int first, int secondValue) {
        return first + secondValue;
    }

    void describe(String name,
                  List<String> aliases,
                  Supplier<String> fallback,
                  boolean verbose,
                  int depth,
                  String separator) {
        @SuppressWarnings("unused")
        String label = name;

        if (verbose) return;
        for (String alias : aliases) if (alias.isEmpty()) continue;
        while (depth > 0) depth--;

        Runnable task = new Runnable() {
            @Override
            public void run() {
            }
        };
        String joined = aliases.stream()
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
