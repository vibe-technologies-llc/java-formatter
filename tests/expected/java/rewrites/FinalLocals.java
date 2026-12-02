package fixtures.rewrites;

import java.util.List;

public class FinalLocals {
    int sum(final List<Integer> values, final int offset, final int limit) {
        int total = offset;
        int count = 0;
        final String label = "sum";
        int unassigned;

        for (final int value : values) {
            total += value;
            count++;
        }
        for (final Integer boxed : values)
            System.out.println(boxed);
        unassigned = count;

        final Runnable report = () -> System.out.println(label);

        report.run();
        try {
            return total / limit;
        } catch (ArithmeticException e) {
            return unassigned;
        }
    }

    abstract static class Base {
        abstract void hook(int value);
    }
}
