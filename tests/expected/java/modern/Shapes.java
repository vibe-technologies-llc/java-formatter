package fixtures.modern;

import java.util.List;
import java.util.Objects;

public sealed interface Shapes permits Shapes.Circle, Shapes.Square, Shapes.Polygon {
    record Circle(double radius) implements Shapes {
        public Circle {
            if (radius < 0)
                throw new IllegalArgumentException("radius must not be negative: " + radius);
        }
    }

    record Square(double side) implements Shapes {}

    non-sealed interface Polygon extends Shapes {
        List<Double> sides();
    }

    static double area(Shapes shape) {
        return switch (shape) {
            case Circle c when c.radius() == 0 -> 0;
            case Circle(double r) -> Math.PI * r * r;
            case Square(var side) -> side * side;
            case Polygon p -> {
                double total = 0;

                for (double s : p.sides())
                    total += s;
                yield total;
            }
        };
    }

    static String describe(Object value) {
        if (value instanceof Circle(double r) && r > 10)
            return "large circle";
        if (value instanceof String s && !s.isEmpty()) {
            return "text " + s;
        }

        var text = Objects.toString(value);

        return switch (text.length()) {
            case 0, 1 -> "short";
            default -> {
                yield "long " + text;
            }
        };
    }

    static int unnamed(List<Shapes> shapes) {
        int count = 0;

        for (Shapes _ : shapes)
            count++;
        return count;
    }
}
