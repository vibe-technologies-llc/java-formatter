package fixtures.rewrites;

public class RedundantModifiersUnsorted {
    interface Fields {
        static public final int FIRST = 1;

        final
        // kept
        public int SECOND = 2;

        /** Documented. */
        final static public int THIRD = 3;
    }

    interface Methods {
        abstract public void unsorted();

        @Deprecated
        abstract @SuppressWarnings("unused") public void annotated();

        public static void kept() {}
    }

    static final class Closed {
        final synchronized void locked() {}

        static final void helper() {}
    }

    public final void open() {}
}
