package fixtures.rewrites;

public final class RedundantModifiers {

    public interface Shape {

        double UNIT = 1.0;
        double HALF = UNIT / 2, QUARTER = UNIT / 4;

        double area();

        default double twice() {
            return area() * 2;
        }

        static Shape unit() {
            return () -> UNIT;
        }

        private double half() {
            return area() / 2;
        }

        class Square implements Shape {

            public double area() {
                return UNIT;
            }

            public final double side() {
                return UNIT;
            }
        }

        interface Named {
        }

        enum Kind {
            ROUND, SQUARE
        }

        record Size(double width) {
        }

        @interface Tag {
        }
    }

    public @interface Column {
        String name();

        int width() default 10;

        int LIMIT = 80;

        enum Align {
            LEFT, RIGHT
        }
    }

    interface Visitor {
    }

    protected enum Color {
        RED, GREEN;

        Color() {
        }

        public String lower() {
            return name().toLowerCase();
        }

        static final int COUNT = 2;
    }

    enum Planet {
        MERCURY {
            @Override
            double mass() {
                return 1;
            }
        };

        Planet() {
        }

        final double weight() {
            return mass() * 9.8;
        }

        double mass() {
            return 0;
        }
    }

    record Point(int x, int y) {

        public int sum() {
            return x + y;
        }
    }

    public static class Holder {

        public static final int SIZE = 1;

        public final void kept() {
        }

        private interface Inner {
        }

        abstract static class Base {
        }
    }

    @interface Legacy {
    }

    public void finished() {
    }

    public @SuppressWarnings("unused") String tagged() {
        return "";
    }

    public static final int TOTAL = 3;

    void locals() {
        interface Local {
        }

        enum Direction {
            UP;

            Direction() {
            }

            int sign() {
                return 1;
            }
        }

        record Pair(int left, int right) {

            int sum() {
                return left + right;
            }
        }

        Object anonymous = new Object() {
            enum Inner {
                X
            }

            public final String text() {
                return "x";
            }
        };
    }

    interface Commented {

        /** Documented. */
        void documented();

        public /* kept */ void inlineAfter();

        /* kept */ public void inlineBefore();

        public // kept
        void trailing();

        public
        // kept
        abstract void between();

        @Deprecated
        void annotated();

        @Deprecated int ANNOTATED = 1;

        @Deprecated /* kept */ public static final int AFTER_ANNOTATION = 2;
    }

    interface Sorted {

        int FIRST = 1;

        void unsorted();

        public @SuppressWarnings("unused") String typed();

        // moved
        int MOVED = 2;
    }

    interface Untouched {

        // @formatter:off
        public   abstract void verbatim();
        // @formatter:on

        void formatted();
    }
}
