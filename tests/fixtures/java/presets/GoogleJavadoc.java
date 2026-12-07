package fixtures.presets;

import java.util.Optional;

/**
 * The google preset turns Javadoc reflow on. This sentence is long enough that it wraps at a hundred columns.
 * <p>
 * A second paragraph.
 * @param <T> the value type
 */
public class GoogleJavadoc<T> {
    private T value;

    /**
     * Returns the value, if any.
     * @return the value wrapped in an {@link Optional}, which is empty when no value has been set on this holder
     */
    public Optional<T> get() {
        return Optional.ofNullable(value);
    }

    /** Sets the value. */
    public void set(T value) {
        this.value = value;
    }
}
