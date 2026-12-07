package fixtures.basics;

import java.util.ArrayList;
import java.util.Comparator;
import java.util.List;
import java.util.Map;
import java.util.concurrent.Callable;
import java.util.function.Function;
import java.util.stream.Collectors;

public class Wrapping<K extends Comparable<K>, V>
    extends ArrayList<Map.Entry<K, V>>
    implements Comparable<Wrapping<K, V>>, Callable<List<V>> {

    private final Map<K, List<V>> grouped = Map.of();

    public static <T, R> List<R> transformEverythingInTheListUsingTheFunction(List<T> input,
                                                                              Function<? super T, ? extends R> mapper,
                                                                              Comparator<? super R> order)
        throws IllegalStateException, UnsupportedOperationException {
        return input.stream().map(mapper).filter(value -> value != null).sorted(order).collect(Collectors.toList());
    }

    public List<V> call() {
        List<V> values = new ArrayList<>();

        grouped.forEach((key, list) -> {
            if (key != null) values.addAll(list);
        });

        boolean interesting = values.size() > 10 && values.size() < 1000
            || values.isEmpty() && grouped.isEmpty()
            || grouped.size() == 1;
        String label = interesting
            ? "this collection is interesting enough to mention in the logs"
            : "nothing to see here at all, move along";

        System.out.println(
            String.format("%s has %d values grouped under %d keys", label, values.size(), grouped.size()));

        int[] numbers = {
            1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25, 26, 27, 28, 29,
            30
        };
        Runnable task = () -> System.out.println(numbers.length);

        task.run();
        return values;
    }

    @Override
    public int compareTo(Wrapping<K, V> other) {
        return Integer.compare(size(), other.size());
    }
}
