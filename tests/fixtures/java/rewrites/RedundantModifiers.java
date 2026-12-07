package fixtures.rewrites;

public final class RedundantModifiers {
    public abstract interface Shape {
        public static final double UNIT = 1.0;
        public static final double HALF = UNIT / 2, QUARTER = UNIT / 4;

        public abstract double area();

        public default double twice() {
            return area() * 2;
        }

        public static Shape unit() {
            return () -> UNIT;
        }

        private double half() {
            return area() / 2;
        }

        public static class Square implements Shape {
            public double area() {
                return UNIT;
            }

            public final double side() {
                return UNIT;
            }
        }

        public static interface Named {}

        public static enum Kind { ROUND, SQUARE }

        public static record Size(double width) {}

        public static @interface Tag {}
    }

    public static @interface Column {
        public abstract String name();

        public abstract int width() default 10;

        public static final int LIMIT = 80;

        public static enum Align { LEFT, RIGHT }
    }

    static interface Visitor {}

    protected static enum Color {
        RED, GREEN;

        private Color() {}

        public final String lower() {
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

        private Planet() {}

        final double weight() {
            return mass() * 9.8;
        }

        double mass() {
            return 0;
        }
    }

    static record Point(int x, int y) {
        public final int sum() {
            return x + y;
        }
    }

    public static class Holder {
        public static final int SIZE = 1;

        public final void kept() {}

        private static interface Inner {}

        abstract static class Base {}
    }

    static abstract @interface Legacy {}

    public final void finished() {}

    public final @SuppressWarnings("unused") String tagged() {
        return "";
    }

    public static final int TOTAL = 3;

    void locals() {
        abstract interface Local {}

        enum Direction {
            UP;

            private Direction() {}

            final int sign() {
                return 1;
            }
        }

        record Pair(int left, int right) {
            final int sum() {
                return left + right;
            }
        }

        Object anonymous = new Object() {
            static enum Inner { X }

            public final String text() {
                return "x";
            }
        };
    }

    interface Commented {
        /** Documented. */
        public void documented();

        public /* kept */ void inlineAfter();

        /* kept */ public void inlineBefore();

        public // kept
        void trailing();

        public
        // kept
        abstract void between();

        @Deprecated
        public abstract void annotated();

        @Deprecated public static final int ANNOTATED = 1;

        @Deprecated /* kept */ public static final int AFTER_ANNOTATION = 2;
    }

    interface Sorted {
        static public final int FIRST = 1;

        abstract public void unsorted();

        public @SuppressWarnings("unused") String typed();

        final
        // moved
        public int MOVED = 2;
    }

    interface Untouched {
        // @formatter:off
        public   abstract void verbatim();
        // @formatter:on

        public abstract void formatted();
    }
}
