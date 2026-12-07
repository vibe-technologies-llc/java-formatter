package fixtures.basics;

import java.io.IOException;
import java.io.Serializable;
import java.util.ArrayList;
import java.util.List;
import java.util.Map;
import java.util.concurrent.Callable;
import java.util.function.Function;
import java.util.function.Supplier;

public class FillWrapping
        extends ArrayList<String>
        implements Serializable, Comparable<FillWrapping>, Callable<String>,
        Cloneable, Runnable {
    sealed interface Shape
            extends Serializable, Comparable<Shape>, Cloneable, Runnable,
            Supplier<String>
            permits Circle, Square, Triangle, Hexagon {}

    record Circle(int radius) implements Shape {
        public int compareTo(Shape other) {
            return 0;
        }

        public void run() {}

        public String get() {
            return "circle";
        }
    }

    record Square(int side) implements Shape {
        public int compareTo(Shape other) {
            return 0;
        }

        public void run() {}

        public String get() {
            return "square";
        }
    }

    record Triangle(int first, int second, int third) implements Shape {
        public int compareTo(Shape other) {
            return 0;
        }

        public void run() {}

        public String get() {
            return "triangle";
        }
    }

    record Hexagon(int first, int second, int third, int fourth, int fifth,
            int sixth, int seventh)
            implements Shape {
        public int compareTo(Shape other) {
            return 0;
        }

        public void run() {}

        public String get() {
            return "hexagon";
        }
    }

    enum Colour {
        RED("red", 255, 0, 0,
                "the colour of fire engines, post boxes and ripe tomatoes"),
        GREEN("green", 0, 255, 0, "grass");

        Colour(String name, int red, int green, int blue, String description) {}
    }

    private final String name;

    public FillWrapping(String name, int first, int second, int third,
            int fourth, int fifth, int sixth) {
        super(
                List.of(name, String.valueOf(first), String.valueOf(second),
                        String.valueOf(third), String.valueOf(fourth)));
        this.name = name;
    }

    public static String describe(String label, int count, long total,
            double average, boolean verbose, Object extra)
            throws IOException, IllegalStateException,
            UnsupportedOperationException {
        return String.format("%s %d %d %f %b %s %s %s", label, count, total,
                average, verbose, extra, label, extra);
    }

    public static String nested(Map<String, List<Integer>> values,
            Function<String, Integer> lookup)
            throws IOException {
        String combined = describe(
                describe("the first label is long enough", 1, 2L, 3.0, true,
                        null),
                values.size(), 0L, 1.5, false,
                lookup.apply("a key that is rather long"));
        String commented = describe(
                "label",
                1,
                2L, // why two
                3.0,
                true,
                null);
        String hugged = String.valueOf(
                values.computeIfAbsent("a fairly long key to look up", key -> {
                    return new ArrayList<>();
                }));
        String single = describe(
                "a single argument that is far too long to fit on one line", 0,
                0, 0, false, values);

        return combined +
                commented +
                hugged +
                single +
                String.join(", ", "alpha", "beta", "gamma", "delta", "epsilon",
                        "zeta", "eta", "theta");
    }

    public static Object more(List<String> items) throws IOException {
        Object middle = describe("label", items.size(), 2L,
                Double.parseDouble(
                        String.valueOf(items.get(0)).concat(
                                "the rest of a long number")),
                true, items);
        Object created = new FillWrapping("a name for the new object", 1, 2, 3,
                4, 5, 6);
        Object chained = items
                .stream()
                .map(item -> item.trim())
                .filter(item -> !item.isEmpty())
                .reduce("", (left, right) -> left + right,
                        (left, right) -> left + right);
        Object block = describe("""
                a text block
                """, 1, 2L, 3.0, true, items);
        Object lambdas = Map.of("first key",
                items.stream().map(item -> item.length()).toList(),
                "second key", items);
        Object trailing = describe("label", items.size(), 2L, 3.0, true,
                items.get(0)); // a trailing comment
        Object floating = describe("label", items.size(), /* the count */
                2L, 3.0, true,
                "and a last argument that is long enough"); /* last */
        Object inline = describe(
                "label", items.size(), /* total */ 2L, 3.0, true, items);
        Object ownLine = describe(
                "label",
                items.size(),
                2L,
                // the average
                3.0,
                true,
                items);

        return List.of(middle, created, chained, block, lambdas, trailing,
                floating, inline, ownLine);
    }

    public int compareTo(FillWrapping other) {
        return name.compareTo(other.name);
    }

    public String call() {
        return name;
    }

    public void run() {}
}
