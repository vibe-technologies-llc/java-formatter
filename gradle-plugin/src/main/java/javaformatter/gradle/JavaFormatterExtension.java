package javaformatter.gradle;

import org.gradle.api.file.ConfigurableFileCollection;
import org.gradle.api.file.RegularFileProperty;
import org.gradle.api.provider.MapProperty;
import org.gradle.api.provider.Property;

public abstract class JavaFormatterExtension {
    public abstract Property<String> getExecutable();

    public abstract ConfigurableFileCollection getSource();

    public abstract Property<String> getPreset();

    public abstract MapProperty<String, String> getSettings();

    public abstract RegularFileProperty getConfigFile();

    public abstract Property<Integer> getJobs();

    public abstract Property<Boolean> getChangedOnly();

    public abstract Property<String> getSince();

    public abstract Property<Boolean> getChangedLinesOnly();

    public abstract Property<Boolean> getFormatBeforeCompile();

    public abstract Property<Boolean> getVerifyOnCheck();
}
