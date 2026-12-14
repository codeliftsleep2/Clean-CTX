import java.lang.invoke.MethodType;
import java.nio.charset.StandardCharsets;
import java.nio.file.Path;
import java.util.Base64;
import java.util.TreeSet;
import org.springframework.context.support.GenericApplicationContext;
import org.springframework.web.bind.annotation.GetMapping;
import org.springframework.web.servlet.mvc.method.annotation.RequestMappingHandlerMapping;

/** Reads the initialized mapping registry of the controlled fixture without a listener. */
class ObserveSpringRegistration {
    private static Path origin(Class<?> type) throws Exception {
        return Path.of(type.getProtectionDomain().getCodeSource().getLocation().toURI()).toRealPath();
    }

    private static String encode(String value) {
        return Base64.getEncoder().encodeToString(value.getBytes(StandardCharsets.UTF_8));
    }

    public static void main(String[] args) throws Exception {
        var image = Path.of(args[0]).toRealPath();
        var controller = Class.forName("OrdersController");
        if (!origin(controller).equals(image)) {
            throw new IllegalStateException("Controller was loaded from an unexpected image");
        }
        var rows = new TreeSet<String>();
        try (var context = new GenericApplicationContext()) {
            context.registerBean("ordersController", controller);
            context.registerBean(RequestMappingHandlerMapping.class);
            context.refresh();
            var mappings = context.getBean(RequestMappingHandlerMapping.class);
            for (var mapping : mappings.getHandlerMethods().entrySet()) {
                var handler = mapping.getValue().getMethod();
                if (handler.getDeclaringClass() != controller) {
                    throw new IllegalStateException("Unexpected registered handler: " + handler);
                }
                var descriptor = MethodType.methodType(handler.getReturnType(), handler.getParameterTypes())
                    .toMethodDescriptorString();
                var info = mapping.getKey();
                if (info.getMethodsCondition().getMethods().isEmpty()
                        || !info.getParamsCondition().isEmpty()
                        || !info.getHeadersCondition().isEmpty()
                        || !info.getConsumesCondition().isEmpty()
                        || !info.getProducesCondition().isEmpty()
                        || info.getCustomCondition() != null) {
                    throw new IllegalStateException("Unsupported conditions on fixture registration: " + info);
                }
                for (var method : info.getMethodsCondition().getMethods()) {
                    for (var path : info.getPatternValues()) {
                        if (!rows.add(String.join("\t", handler.getDeclaringClass().getName(),
                                handler.getName(), descriptor, method.name(), path))) {
                            throw new IllegalStateException("Duplicate fixture registration: " + info);
                        }
                    }
                }
            }
        }
        System.out.println("runtime\t" + encode(Runtime.version().toString()));
        for (var type : new Class<?>[] {GetMapping.class, RequestMappingHandlerMapping.class}) {
            System.out.printf("origin\t%s\t%s%n", type.getName(), encode(origin(type).toString()));
        }
        for (var row : rows) {
            System.out.println("mapping\t" + row);
        }
    }
}
