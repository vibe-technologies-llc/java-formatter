package fixtures.basics;

import java.io.BufferedReader;
import java.io.IOException;
import java.io.StringReader;

public class Statements {
    private int counter;

    static {
        System.setProperty("fixtures", "true");
    }

    {
        counter = 1;
    }

    int loops(int[] values) throws IOException {
        int total = 0;

        outer:
        for (int i = 0, j = values.length - 1; i < j; i++, j--) {
            while (values[i] < 0) {
                if (values[i] == -1)
                    continue outer;
                values[i]++;
            }
            do
                total += values[j];
            while (total < 0);
        }
        try (BufferedReader reader = new BufferedReader(new StringReader("a")); var other = new StringReader("b")) {
            total += reader.read() + other.read();
        } catch (IllegalStateException | IllegalArgumentException e) {
            throw e;
        } finally {
            counter++;
        }
        synchronized (this) {
            counter += total;
        }
        switch (total) {
            case 1:
            case 2:
                total++;
                break;
            default:
                total--;
        }

        assert total >= 0 : "total must not be negative";

        return total;
    }

    Object anonymous() {
        return new Object() {
            @Override
            public String toString() {
                return "anonymous";
            }
        };
    }

    enum Level {
        LOW, MEDIUM, HIGH;

        Level next() {
            return values()[(ordinal() + 1) % values().length];
        }
    }

    enum Planet {
        MERCURY(3.303e+23, 2.4397e6),
        EARTH(5.976e+24, 6.37814e6) {
            @Override
            public String toString() {
                return "home";
            }
        };

        private final double mass;
        private final double radius;

        Planet(double mass, double radius) {
            this.mass = mass;
            this.radius = radius;
        }
    }

    @interface Marker {
        String value() default "";

        int[] codes() default {};
    }
}
