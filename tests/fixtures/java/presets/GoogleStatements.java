package fixtures.presets;

import java.util.List;

public class GoogleStatements {

    interface Spaced {

        void run();
    }

    interface Tight {
        void run();
    }

    @interface Marker {


        String value();
    }

    record Pair(int left, int right) {

        Pair {
            assert left < right;
        }
    }

    enum Level {
        LOW,
        HIGH;

        int rank;
    }

    /** Looks up the entry of a very long description, as {@link java.util.Map#getOrDefault(Object, Object) the map} does. */
    int find(List<String> names, boolean quick) {
        for (;;) {
            if (quick) return 0;
            break;
        }
        for (int i = 0;;) break;
        for (int i = 0;; i++) break;
        for (; quick;) quick = false;
        for (String name : names)
            System.out.println(name);
        if (quick)
            return 1;
        else if (names.isEmpty())
            return 2;
        else
            System.out.println(names);
        while (quick) System.out.println("a message that is too long to share the line with its header " + names);

        @SuppressWarnings("unchecked") List<String> first = (List<String>) (Object) names;
        @Deprecated
        int second = 2;
        @SuppressWarnings() int third = 3;
        @Deprecated @SuppressWarnings("unused") final int fourth = 4;
        for (@SuppressWarnings("unused") String name : names) System.out.println(second);

        Runnable runnable = new Runnable() {

            @Override
            public void run() {}
        };
        return third;
    }
}
