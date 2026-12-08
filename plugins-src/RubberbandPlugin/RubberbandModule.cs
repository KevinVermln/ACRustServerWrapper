using AssettoServer.Server.Plugin;
using Autofac;

namespace RubberbandPlugin;

public class RubberbandModule : AssettoServerModule<RubberbandConfiguration>
{
    protected override void Load(ContainerBuilder builder)
    {
        builder.RegisterType<Rubberband>().AsSelf().As<IAssettoServerAutostart>().SingleInstance();
    }
}
