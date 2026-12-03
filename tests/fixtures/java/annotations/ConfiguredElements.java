public class ConfiguredElements {
    @Deprecated(forRemoval = true, since = "9")
    public void old() {}

    @java.lang.Deprecated(forRemoval = false, since = "11")
    public int value;

    @SuppressWarnings(value = "unchecked")
    public void single() {}
}
